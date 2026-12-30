//! 3D models: OBJ, STL (binary and ASCII), PLY (ASCII and little-endian binary) and glTF/GLB
//! (embedded buffers or data: URIs). Rendered in software on the CPU into a bitmap with flat
//! Lambert shading and a z-buffer: no GPU, no extra process, works inside the AppContainer.
//! Dragging the drawing orbits the model; a click rotates it a step. The Preview's zoom and pan
//! work as on a picture.
//!
//! The F6 spike did not put wgpu in the Viewer: its D3D12 device inside the zero-capability
//! AppContainer is unproven, and the runtime shader compiler adds tens of MB to the binary and
//! to the process. This small CPU renderer keeps the light-corpus budget and covers the four
//! common formats; see docs/dev/PROGRESS.md.

use std::sync::Arc;

use super::cards::decode_base64;
use super::{theme, Align, Bitmap, Document, Family, Format, Frame, Item, Measure, OpenContext, Rect, Size, Steps, TextStyle, Viewport};
use crate::i18n;
use std::path::Path;

pub const EXTENSIONS: &[&str] = &["obj", "stl", "ply", "gltf", "glb"];

pub const FORMAT: Format = Format { name: "mesh", extensions: EXTENSIONS, folders: false, open };

/// Limits so a huge model can't take the Viewer down.
const MAX_VERTICES: usize = 2_000_000;
const MAX_TRIANGLES: usize = 1_500_000;
const MAX_FILE: u64 = 256 << 20;
const MAX_RENDER_PIXELS: i32 = 1600;

struct Mesh {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    note: Option<&'static str>,
}

fn open(path: &Path, _ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let len = crate::documents::file_access::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_FILE {
        return Err(i18n::t("mesh.too_large").to_string());
    }
    let bytes = crate::documents::file_access::read(path).map_err(|e| i18n::tf("mesh.cant_read", &[&e.to_string()]))?;
    let ext = super::extension(path);
    let mut mesh = match ext.as_str() {
        "obj" => parse_obj(&String::from_utf8_lossy(&bytes)),
        "stl" => parse_stl(&bytes),
        "ply" => parse_ply(&bytes),
        "gltf" => parse_gltf(&bytes, None),
        "glb" => parse_glb(&bytes),
        _ => Err(i18n::t("mesh.unknown_format").to_string()),
    }?;
    if mesh.vertices.len() > MAX_VERTICES || mesh.triangles.len() > MAX_TRIANGLES {
        mesh.note = Some(i18n::t("mesh.truncated"));
        mesh.triangles.truncate(MAX_TRIANGLES);
        mesh.vertices.truncate(MAX_VERTICES);
        mesh.triangles.retain(|t| t.iter().all(|&i| (i as usize) < mesh.vertices.len()));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Box::new(MeshDocument { mesh, name, yaw: 0.65f32, pitch: -0.45f32, bitmap: None, cached: None, drag_from: None, undo_click: None }))
}

// ---------------------------------------------------------------------------------------------
// Parsers.

fn parse_obj(text: &str) -> Result<Mesh, String> {
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let x = it.next().and_then(|s| s.parse().ok());
                let y = it.next().and_then(|s| s.parse().ok());
                let z = it.next().and_then(|s| s.parse().ok());
                if let (Some(x), Some(y), Some(z)) = (x, y, z) {
                    vertices.push([x, y, z]);
                }
            }
            Some("f") => {
                let idx: Vec<i64> = it.filter_map(|p| p.split('/').next()?.parse::<i64>().ok()).collect();
                let at = |v: i64| if v < 0 { (vertices.len() as i64 + v) as u32 } else { (v - 1).max(0) as u32 };
                for i in 1..idx.len().saturating_sub(1) {
                    triangles.push([at(idx[0]), at(idx[i]), at(idx[i + 1])]);
                }
            }
            _ => {}
        }
        if vertices.len() > MAX_VERTICES {
            break;
        }
    }
    build_mesh(vertices, triangles, None)
}

fn parse_stl(b: &[u8]) -> Result<Mesh, String> {
    if b.len() >= 84 {
        let n = u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize;
        if 84 + n.saturating_mul(50) == b.len() && n > 0 {
            let mut vertices = Vec::with_capacity(n * 3);
            let mut triangles = Vec::with_capacity(n);
            for i in 0..n {
                let at = 84 + i * 50 + 12;
                for k in 0..3 {
                    let p = at + k * 12;
                    let f = |o: usize| f32::from_le_bytes([b[p + o], b[p + o + 1], b[p + o + 2], b[p + o + 3]]);
                    vertices.push([f(0), f(4), f(8)]);
                }
                let base = (i * 3) as u32;
                triangles.push([base, base + 1, base + 2]);
            }
            return build_mesh(vertices, triangles, None);
        }
    }
    // ASCII STL: every three "vertex x y z" lines make a triangle.
    let text = String::from_utf8_lossy(b);
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("vertex") {
            let (x, y, z) = (it.next().and_then(|s| s.parse().ok()), it.next().and_then(|s| s.parse().ok()), it.next().and_then(|s| s.parse().ok()));
            if let (Some(x), Some(y), Some(z)) = (x, y, z) {
                vertices.push([x, y, z]);
                if vertices.len() % 3 == 0 {
                    let base = (vertices.len() - 3) as u32;
                    triangles.push([base, base + 1, base + 2]);
                }
            }
        }
    }
    if vertices.is_empty() {
        return Err(i18n::t("mesh.stl_no_triangles").to_string());
    }
    build_mesh(vertices, triangles, None)
}

fn parse_ply(b: &[u8]) -> Result<Mesh, String> {
    let head_end = memchr::memmem::find(b, b"end_header").ok_or_else(|| i18n::t("mesh.ply_no_header_end"))?;
    let header = String::from_utf8_lossy(&b[..head_end]);
    let mut pos = head_end + b"end_header".len();
    while pos < b.len() && !b[pos].is_ascii_whitespace() {
        pos += 1;
    }
    while pos < b.len() && b[pos].is_ascii_whitespace() {
        pos += 1;
    }
    let mut n_vertices = 0usize;
    let mut n_faces = 0usize;
    let mut binary = false;
    let mut in_vertex = false;
    let mut vprops: Vec<String> = Vec::new();
    for line in header.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["format", "binary_little_endian", ..] => binary = true,
            ["format", "ascii", ..] => binary = false,
            ["element", "vertex", n, ..] => {
                n_vertices = n.parse().unwrap_or(0);
                in_vertex = true;
            }
            ["element", "face", n, ..] => {
                n_faces = n.parse().unwrap_or(0);
                in_vertex = false;
            }
            ["property", ty, name, ..] if in_vertex => vprops.push(format!("{ty}:{name}")),
            _ => {}
        }
    }
    let (mut vertices, mut triangles) = (Vec::with_capacity(n_vertices), Vec::new());
    if binary {
        let stride: usize = vprops
            .iter()
            .map(|p| {
                if p.starts_with("double:") {
                    8
                } else if p.starts_with("uchar:") || p.starts_with("char:") {
                    1
                } else {
                    4
                }
            })
            .sum();
        for i in 0..n_vertices {
            let base = pos + i * stride;
            if base + stride > b.len() {
                break;
            }
            let (mut off, mut xyz) = (0usize, [0f32; 3]);
            for p in &vprops {
                let (ty, name) = p.split_once(':').unwrap_or(("float", ""));
                let size = if ty == "double" {
                    8
                } else if ty == "uchar" || ty == "char" {
                    1
                } else {
                    4
                };
                let at = base + off;
                if name == "x" || name == "y" || name == "z" {
                    let v = if ty == "double" {
                        f64::from_le_bytes(b[at..at + 8].try_into().unwrap_or([0; 8])) as f32
                    } else {
                        f32::from_le_bytes(b[at..at + 4].try_into().unwrap_or([0; 4]))
                    };
                    xyz[["x", "y", "z"].iter().position(|n| *n == name).unwrap_or(0)] = v;
                }
                off += size;
            }
            vertices.push(xyz);
        }
        let mut fp = pos + n_vertices * stride;
        for _ in 0..n_faces.min(MAX_TRIANGLES) {
            if fp >= b.len() {
                break;
            }
            let count = b[fp] as usize;
            fp += 1;
            if count < 3 || fp + count * 4 > b.len() {
                fp += count * 4;
                continue;
            }
            let mut idx = Vec::with_capacity(count);
            for k in 0..count {
                idx.push(u32::from_le_bytes(b[fp + k * 4..fp + k * 4 + 4].try_into().unwrap_or([0; 4])));
            }
            fp += count * 4;
            for k in 1..count - 1 {
                triangles.push([idx[0], idx[k], idx[k + 1]]);
            }
        }
    } else {
        let text = String::from_utf8_lossy(&b[pos..]);
        let mut lines = text.lines();
        for _ in 0..n_vertices {
            let Some(line) = lines.next() else { break };
            let nums: Vec<f32> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if nums.len() >= 3 {
                vertices.push([nums[0], nums[1], nums[2]]);
            }
        }
        for _ in 0..n_faces {
            let Some(line) = lines.next() else { break };
            let idx: Vec<u32> = line.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if idx.len() >= 4 && idx[0] as usize >= 3 && idx.len() > idx[0] as usize {
                for k in 1..idx[0] as usize - 1 {
                    triangles.push([idx[1], idx[1 + k], idx[2 + k]]);
                }
            }
        }
    }
    build_mesh(vertices, triangles, None)
}

fn parse_glb(b: &[u8]) -> Result<Mesh, String> {
    if b.len() < 20 || &b[..4] != b"glTF" {
        return Err(i18n::t("mesh.not_glb").to_string());
    }
    let mut off = 12usize;
    let mut json = None;
    let mut bin = None;
    while off + 8 <= b.len() {
        let len = u32::from_le_bytes(b[off..off + 4].try_into().unwrap_or([0; 4])) as usize;
        let kind = &b[off + 4..off + 8];
        let data = b.get(off + 8..off + 8 + len).unwrap_or(&[]);
        match kind {
            b"JSON" => json = Some(String::from_utf8_lossy(data).into_owned()),
            b"BIN\0" => bin = Some(data),
            _ => {}
        }
        off += 8 + len + ((4 - len % 4) % 4);
    }
    let json = json.ok_or_else(|| i18n::t("mesh.glb_no_json"))?;
    parse_gltf(json.as_bytes(), bin)
}

fn parse_gltf(b: &[u8], glb_bin: Option<&[u8]>) -> Result<Mesh, String> {
    let doc: serde_json::Value = serde_json::from_slice(b).map_err(|e| i18n::tf("mesh.gltf_bad_json", &[&e.to_string()]))?;
    let buffers: Vec<Vec<u8>> = doc["buffers"]
        .as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, buf)| {
                    let uri = buf["uri"].as_str().unwrap_or("");
                    if let Some(data) = uri.strip_prefix("data:") {
                        let b64 = data.split_once(',').map_or("", |(_, b)| b);
                        decode_base64(b64.as_bytes(), 0..b64.len())
                    } else if uri.is_empty() && i == 0 {
                        glb_bin.unwrap_or(&[]).to_vec()
                    } else {
                        Vec::new()
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let views = doc["bufferViews"].as_array().cloned().unwrap_or_default();
    let accessors = doc["accessors"].as_array().cloned().unwrap_or_default();
    let slice = |acc: usize| -> Option<(&[u8], usize, usize, usize)> {
        let a = accessors.get(acc)?;
        let bv = views.get(a["bufferView"].as_u64()? as usize)?;
        let buf = buffers.get(bv["buffer"].as_u64()? as usize)?;
        let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = a["count"].as_u64()? as usize;
        let stride = bv["byteStride"].as_u64().map(|s| s as usize).unwrap_or(0);
        Some((buf.get(base..)?, count, stride, a["componentType"].as_u64().unwrap_or(5126) as usize))
    };
    let (mut vertices, mut triangles) = (Vec::new(), Vec::new());
    let meshes = doc["meshes"].as_array().cloned().unwrap_or_default();
    for mesh in &meshes {
        for prim in mesh["primitives"].as_array().cloned().unwrap_or_default() {
            let Some(pos_idx) = prim["attributes"]["POSITION"].as_u64() else { continue };
            let Some((buf, count, stride, _)) = slice(pos_idx as usize) else { continue };
            let step = if stride == 0 { 12 } else { stride };
            let base = vertices.len() as u32;
            for i in 0..count {
                let at = i * step;
                let Some(s) = buf.get(at..at + 12) else { break };
                let f = |o: usize| f32::from_le_bytes([s[o], s[o + 1], s[o + 2], s[o + 3]]);
                vertices.push([f(0), f(4), f(8)]);
            }
            if let Some(idx_idx) = prim["indices"].as_u64() {
                if let Some((ib, n, _, comp)) = slice(idx_idx as usize) {
                    let get = |i: usize| -> u32 {
                        match comp {
                            5121 => ib.get(i).copied().unwrap_or(0) as u32,
                            5123 => u16::from_le_bytes(ib.get(i * 2..i * 2 + 2).and_then(|s| s.try_into().ok()).unwrap_or([0; 2])) as u32,
                            _ => u32::from_le_bytes(ib.get(i * 4..i * 4 + 4).and_then(|s| s.try_into().ok()).unwrap_or([0; 4])),
                        }
                    };
                    for t in (0..n.saturating_sub(2)).step_by(3) {
                        triangles.push([base + get(t), base + get(t + 1), base + get(t + 2)]);
                    }
                }
            } else {
                for t in (0..count.saturating_sub(2)).step_by(3) {
                    triangles.push([base + t as u32, base + t as u32 + 1, base + t as u32 + 2]);
                }
            }
        }
    }
    let note = if buffers.iter().any(|b| b.is_empty()) { Some(i18n::t("mesh.external_buffers")) } else { None };
    build_mesh(vertices, triangles, note)
}

fn build_mesh(vertices: Vec<[f32; 3]>, triangles: Vec<[u32; 3]>, note: Option<&'static str>) -> Result<Mesh, String> {
    if vertices.is_empty() || triangles.is_empty() {
        return Err(i18n::t("mesh.no_triangles").to_string());
    }
    let n = vertices.len() as u32;
    let triangles: Vec<[u32; 3]> = triangles.into_iter().filter(|t| t.iter().all(|&i| i < n)).collect();
    if triangles.is_empty() {
        return Err(i18n::t("mesh.faces_no_vertices").to_string());
    }
    Ok(Mesh { vertices, triangles, note })
}

// ---------------------------------------------------------------------------------------------
// Software renderer and document.

struct MeshDocument {
    mesh: Mesh,
    name: String,
    yaw: f32,
    pitch: f32,
    bitmap: Option<(i32, i32, Arc<Bitmap>)>,
    cached: Option<(i32, i32, u32, u32, u64)>,
    drag_from: Option<(i32, i32)>,
    /// Rotation before the last click's step, undone by the first real drag.
    undo_click: Option<(f32, f32)>,
}

impl MeshDocument {
    fn render(&mut self, w: i32, h: i32) -> (i32, i32, Arc<Bitmap>) {
        let key = (w, h, self.yaw.to_bits(), self.pitch.to_bits(), self.mesh.triangles.len() as u64);
        if self.cached == Some(key) {
            if let Some(b) = &self.bitmap {
                return b.clone();
            }
        }
        let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for v in &self.mesh.vertices {
            for i in 0..3 {
                min[i] = min[i].min(v[i]);
                max[i] = max[i].max(v[i]);
            }
        }
        let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0];
        let extent = (max[0] - min[0]).max(max[1] - min[1]).max(max[2] - min[2]).max(1e-6);
        let (cy, sy, cp, sp) = (self.yaw.cos(), self.yaw.sin(), self.pitch.cos(), self.pitch.sin());
        let project = |v: [f32; 3]| -> [f32; 3] {
            let p = [(v[0] - center[0]) / extent, (v[1] - center[1]) / extent, (v[2] - center[2]) / extent];
            let x = p[0] * cy - p[2] * sy;
            let z1 = p[0] * sy + p[2] * cy;
            let y = p[1] * cp - z1 * sp;
            let z = p[1] * sp + z1 * cp;
            [x, y, z]
        };
        let projected: Vec<[f32; 3]> = self.mesh.vertices.iter().map(|&v| project(v)).collect();
        let (bw, bh) = (w.clamp(1, MAX_RENDER_PIXELS), h.clamp(1, MAX_RENDER_PIXELS));
        let pal = theme::palette();
        let bg = (pal.paper.r, pal.paper.g, pal.paper.b);
        let mut pixels = vec![0u8; (bw * bh * 4) as usize];
        let mut depth = vec![f32::INFINITY; (bw * bh) as usize];
        for p in pixels.chunks_exact_mut(4) {
            p[0] = bg.2;
            p[1] = bg.1;
            p[2] = bg.0;
        }
        let scale = (bw.min(bh) as f32) * 0.42;
        let (cx, cyy) = (bw as f32 / 2.0, bh as f32 / 2.0);
        let sx = |v: [f32; 3]| cx + v[0] * scale;
        let sy = |v: [f32; 3]| cyy - v[1] * scale;
        {
            // A faint ground grid under the model, depth-tested so the model hides it.
            let grid = (pal.grid.r, pal.grid.g, pal.grid.b);
            // Just below the lowest vertex, so faces lying on the ground don't z-fight it.
            let ground = min[1] - extent * 0.01;
            let (gx, gz, half, step) = (center[0], center[2], extent * 0.75, extent * 0.25);
            let mut draw = |a: [f32; 3], b: [f32; 3]| {
                let (x0, y0, z0) = (sx(a), sy(a), a[2]);
                let (x1, y1, z1) = (sx(b), sy(b), b[2]);
                let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil() as i32;
                if steps == 0 {
                    return;
                }
                for i in 0..=steps {
                    let t = i as f32 / steps as f32;
                    let px = (x0 + (x1 - x0) * t).round() as i32;
                    let py = (y0 + (y1 - y0) * t).round() as i32;
                    if px < 0 || py < 0 || px >= bw || py >= bh {
                        continue;
                    }
                    let z = z0 + (z1 - z0) * t;
                    let idx = (py * bw + px) as usize;
                    if z < depth[idx] {
                        depth[idx] = z;
                        pixels[idx * 4] = grid.2;
                        pixels[idx * 4 + 1] = grid.1;
                        pixels[idx * 4 + 2] = grid.0;
                    }
                }
            };
            for k in -3..=3 {
                let o = k as f32 * step;
                draw(project([gx - half, ground, gz + o]), project([gx + half, ground, gz + o]));
                draw(project([gx + o, ground, gz - half]), project([gx + o, ground, gz + half]));
            }
        }
        let light = [0.4f32, 0.7, 0.58];
        let base = if pal.dark { (0.35, 0.55, 0.85) } else { (0.20, 0.42, 0.78) };
        for t in &self.mesh.triangles {
            let (a, b, c) = (projected[t[0] as usize], projected[t[1] as usize], projected[t[2] as usize]);
            let (ab, ac) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [ab[1] * ac[2] - ab[2] * ac[1], ab[2] * ac[0] - ab[0] * ac[2], ab[0] * ac[1] - ab[1] * ac[0]];
            let nl = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if nl < 1e-12 {
                continue;
            }
            let nl2 = (light[0] * light[0] + light[1] * light[1] + light[2] * light[2]).sqrt();
            let lambert = ((n[0] * light[0] + n[1] * light[1] + n[2] * light[2]) / (nl * nl2)).abs().max(0.18);
            let (r, g, bl) = ((base.0 * lambert * 255.0) as u8, (base.1 * lambert * 255.0) as u8, (base.2 * lambert * 255.0) as u8);
            let (x0, y0, z0) = (sx(a), sy(a), a[2]);
            let (x1, y1, z1) = (sx(b), sy(b), b[2]);
            let (x2, y2, z2) = (sx(c), sy(c), c[2]);
            let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
            if area.abs() < 1e-6 {
                continue;
            }
            let (minx, maxx) = (x0.min(x1).min(x2).floor().max(0.0) as i32, x0.max(x1).max(x2).ceil().min(bw as f32 - 1.0) as i32);
            let (miny, maxy) = (y0.min(y1).min(y2).floor().max(0.0) as i32, y0.max(y1).max(y2).ceil().min(bh as f32 - 1.0) as i32);
            for py in miny..=maxy {
                for px in minx..=maxx {
                    let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = ((x1 - x0) * (fy - y0) - (fx - x0) * (y1 - y0)) / area;
                    let w1 = ((fx - x0) * (y2 - y0) - (x2 - x0) * (fy - y0)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                        let z = w0 * z0 + w1 * z1 + w2 * z2;
                        let i = (py * bw + px) as usize;
                        if z < depth[i] {
                            depth[i] = z;
                            pixels[i * 4] = bl;
                            pixels[i * 4 + 1] = g;
                            pixels[i * 4 + 2] = r;
                        }
                    }
                }
            }
        }
        let bitmap = Arc::new(Bitmap { alpha: false, width: bw, height: bh, bgrx: pixels });
        self.bitmap = Some((bw, bh, bitmap.clone()));
        self.cached = Some(key);
        (bw, bh, bitmap)
    }
}

impl Document for MeshDocument {
    fn kind(&self) -> &'static str {
        "mesh"
    }

    fn view(&mut self, vp: &Viewport, m: &dyn Measure) -> Frame {
        let pal = theme::palette();
        let style = TextStyle { family: Family::Sans, ..TextStyle::sized(vp.px(11)).colored(pal.muted) };
        let lh = m.line_height(&style).max(1);
        let header = lh + vp.px(6);
        let (w, h) = ((vp.width - vp.px(16)).max(16), (vp.height - header - vp.px(8)).max(16));
        let (bw, bh, bitmap) = self.render(w, h);
        let steps = Steps { line_x: 32, line_y: 32, page_y: (vp.height - 32).max(32), wheel_y: 96 };
        let mut f = Frame::new(pal.paper, Size { width: vp.width, height: vp.height }, steps);
        f.text(
            Rect::new(vp.px(8), vp.px(4), vp.width - vp.px(16), lh),
            i18n::tf("mesh.header", &[&self.name, &self.mesh.vertices.len().to_string(), &self.mesh.triangles.len().to_string()]),
            style,
        );
        f.items.push(Item::Bitmap { rect: Rect::new(vp.px(8), header, bw, bh), bitmap });
        if let Some(note) = self.mesh.note {
            f.text(Rect::new(vp.px(8), header + bh + vp.px(4), vp.width - vp.px(16), lh), note, TextStyle { align: Align::Left, ..style });
        }
        f
    }

    fn click(&mut self, vp: &Viewport, _measure: &dyn Measure, x: i32, y: i32) -> Option<Viewport> {
        self.drag_from = Some((x, y));
        self.undo_click = Some((self.yaw, self.pitch));
        self.yaw += 0.35;
        self.pitch = (self.pitch + 0.08).clamp(-1.4, 1.4);
        Some(*vp)
    }

    fn drag(&mut self, _vp: &Viewport, x: i32, y: i32) -> bool {
        let Some((px, py)) = self.drag_from.replace((x, y)) else { return false };
        let (dx, dy) = (x - px, y - py);
        if dx == 0 && dy == 0 {
            return false;
        }
        let (old_yaw, old_pitch) = (self.yaw, self.pitch);
        if let Some((yaw, pitch)) = self.undo_click.take() {
            self.yaw = yaw;
            self.pitch = pitch;
        }
        self.yaw += dx as f32 * 0.01;
        self.pitch = (self.pitch + dy as f32 * 0.01).clamp(-1.4, 1.4);
        if self.yaw != old_yaw || self.pitch != old_pitch {
            self.cached = None;
        }
        true
    }
}
