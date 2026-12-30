//! 3D mesh formats: OBJ, STL (ASCII and binary), PLY and glTF/GLB parse and render to a software bitmap.

mod support;

use quickloop::documents::{self, FixedMeasure, Item, OpenContext, Viewport};
use support::TempDir;

fn open(dir: &TempDir, name: &str, bytes: &[u8]) -> Box<dyn documents::Document> {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    documents::open(&p, &OpenContext::default())
}

fn has_bitmap(doc: &mut Box<dyn documents::Document>) -> bool {
    let f = doc.view(&Viewport::new(400, 300), &FixedMeasure);
    f.items.iter().any(|i| matches!(i, Item::Bitmap { bitmap, .. } if bitmap.bgrx.iter().any(|&b| b != 0)))
}

fn pixels(doc: &mut Box<dyn documents::Document>, vp: &Viewport) -> Vec<u8> {
    let f = doc.view(vp, &FixedMeasure);
    f.items
        .iter()
        .find_map(|i| match i {
            Item::Bitmap { bitmap, .. } => Some(bitmap.bgrx.clone()),
            _ => None,
        })
        .expect("the mesh view has a bitmap")
}

const OBJ: &str = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\nf 1 2 4\nf 2 3 4\nf 1 3 4\n";

#[test]
fn drag_orbits_the_model_after_a_click() {
    let dir = TempDir::new("mesh-drag");
    let mut doc = open(&dir, "tetra.obj", OBJ.as_bytes());
    let vp = Viewport::new(400, 300);
    assert!(doc.click(&vp, &FixedMeasure, 100, 100).is_some());
    let before = pixels(&mut doc, &vp);
    assert!(!doc.drag(&vp, 100, 100), "a drag that doesn't move changes nothing");
    assert!(doc.drag(&vp, 140, 100), "dragging orbits the model");
    let after = pixels(&mut doc, &vp);
    assert_ne!(before, after, "the drag repaints a new view");
    let f = doc.view(&vp, &FixedMeasure);
    assert!(f.texts().iter().any(|t| t.contains("drag or click to rotate")), "{:?}", f.texts());
}

fn differing_pixels(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(x, y)| x != y).count()
}

#[test]
fn drag_cancels_the_click_step_so_the_model_does_not_jump() {
    let dir = TempDir::new("mesh-no-jump");
    let vp = Viewport::new(400, 300);
    let initial = pixels(&mut open(&dir, "base.obj", OBJ.as_bytes()), &vp);
    let mut clicked = open(&dir, "clicked.obj", OBJ.as_bytes());
    assert!(clicked.click(&vp, &FixedMeasure, 100, 100).is_some());
    let click_only = pixels(&mut clicked, &vp);
    let mut dragged = open(&dir, "dragged.obj", OBJ.as_bytes());
    assert!(dragged.click(&vp, &FixedMeasure, 100, 100).is_some());
    assert!(dragged.drag(&vp, 101, 100), "the first pixel of movement orbits");
    let after_drag = pixels(&mut dragged, &vp);
    let jump = differing_pixels(&initial, &click_only);
    assert!(jump > 100, "a click alone rotates the model ({jump} pixels change)");
    assert!(differing_pixels(&click_only, &after_drag) > 100, "press+drag differs clearly from click alone");
    // Dragging back to the press point leaves only the 1px orbit delta: no click step remains.
    assert!(dragged.drag(&vp, 100, 100));
    let back = pixels(&mut dragged, &vp);
    let residual = differing_pixels(&initial, &back);
    assert!(residual * 10 < jump, "press+drag must not apply the click jump ({residual} pixels differ from initial, click alone {jump})");
}

#[test]
fn drag_returns_true_when_pitch_is_saturated_but_the_pointer_moves() {
    let dir = TempDir::new("mesh-saturated");
    let mut doc = open(&dir, "tetra.obj", OBJ.as_bytes());
    let vp = Viewport::new(400, 300);
    assert!(!doc.drag(&vp, 10, 10), "no anchor yet");
    assert!(doc.click(&vp, &FixedMeasure, 100, 100).is_some());
    assert!(doc.drag(&vp, 100, 300), "pitch clamps at the top");
    assert!(doc.drag(&vp, 100, 350), "still consumes movement with pitch saturated and no yaw change");
    assert!(!doc.drag(&vp, 100, 350), "no pointer movement consumes nothing");
}

#[test]
fn render_draws_a_stable_ground_grid_under_the_model() {
    let dir = TempDir::new("mesh-grid");
    let mut doc = open(&dir, "tetra.obj", OBJ.as_bytes());
    let vp = Viewport::new(400, 300);
    let pal = documents::theme::palette();
    let grid = [pal.grid.b, pal.grid.g, pal.grid.r];
    let bg = [pal.paper.b, pal.paper.g, pal.paper.r];
    let first = pixels(&mut doc, &vp);
    let second = pixels(&mut doc, &vp);
    assert_eq!(first, second, "the cached render is stable");
    let grid_pixels = first.chunks_exact(4).filter(|p| p[..3] == grid).count();
    let model_pixels = first.chunks_exact(4).filter(|p| p[..3] != grid && p[..3] != bg).count();
    assert!(grid_pixels > 10, "the ground grid is drawn ({grid_pixels} pixels)");
    assert!(model_pixels > 100, "the model is still drawn ({model_pixels} pixels)");
}

#[test]
fn obj_renders_a_tetrahedron_and_click_rotates() {
    let dir = TempDir::new("mesh-obj");
    let mut doc = open(&dir, "tetra.obj", OBJ.as_bytes());
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));
    let vp = Viewport::new(400, 300);
    let f = doc.view(&vp, &FixedMeasure);
    assert!(f.texts().iter().any(|t| t.contains("4 vertices") && t.contains("4 triangles")), "{:?}", f.texts());
    assert!(doc.click(&vp, &FixedMeasure, 10, 10).is_some(), "click rotates and repaints");
    assert!(has_bitmap(&mut doc));
}

#[test]
fn stl_ascii_and_binary_parse() {
    let dir = TempDir::new("mesh-stl");
    let ascii = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
    let mut doc = open(&dir, "tri.stl", ascii.as_bytes());
    assert_eq!(doc.kind(), "mesh");
    let f = doc.view(&Viewport::new(400, 300), &FixedMeasure);
    assert!(f.texts().iter().any(|t| t.contains("3 vertices") && t.contains("1 triangles")), "{:?}", f.texts());
    assert!(has_bitmap(&mut doc));

    let mut bin = vec![0u8; 80];
    bin.extend_from_slice(&1u32.to_le_bytes());
    bin.extend_from_slice(&[0u8; 12]); // normal
    for v in [[0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    bin.extend_from_slice(&0u16.to_le_bytes());
    let mut doc = open(&dir, "tri-binary.stl", &bin);
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));
}

#[test]
fn ply_ascii_and_binary_parse() {
    let dir = TempDir::new("mesh-ply");
    let ascii = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mut doc = open(&dir, "tri.ply", ascii.as_bytes());
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));

    let header = "ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
    let mut bin = header.as_bytes().to_vec();
    for v in [[0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    bin.push(3);
    for i in 0u32..3 {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let mut doc = open(&dir, "tri-bin.ply", &bin);
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));
}

#[test]
fn gltf_with_an_embedded_buffer_and_glb_parse() {
    let dir = TempDir::new("mesh-gltf");
    // Positions: three float3 = 36 bytes, then three uint16 indices padded to 4 bytes = 8 bytes.
    let mut bin = Vec::new();
    for v in [[0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for f in v {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    bin.extend_from_slice(&0u16.to_le_bytes());
    bin.extend_from_slice(&1u16.to_le_bytes());
    bin.extend_from_slice(&2u16.to_le_bytes());
    bin.extend_from_slice(&0u16.to_le_bytes());
    let b64 = b64(&bin);
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{},"uri":"data:application/octet-stream;base64,{}"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}]}}"#,
        bin.len(),
        b64
    );
    let mut doc = open(&dir, "tri.gltf", json.as_bytes());
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));

    // GLB: JSON chunk + BIN chunk.
    let j = r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":44}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":6}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}]}"#;
    let mut glb = b"glTF".to_vec();
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&((12 + 8 + j.len() + (4 - j.len() % 4) % 4 + 8 + bin.len()) as u32).to_le_bytes());
    glb.extend_from_slice(&(j.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(j.as_bytes());
    while !glb.len().is_multiple_of(4) {
        glb.push(b' ');
    }
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    let mut doc = open(&dir, "tri.glb", &glb);
    assert_eq!(doc.kind(), "mesh");
    assert!(has_bitmap(&mut doc));
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if c.len() > 1 { T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { T[(b[2] & 63) as usize] as char } else { '=' });
    }
    out
}

#[test]
fn damaged_or_empty_models_show_a_file_card() {
    let dir = TempDir::new("mesh-bad");
    let doc = open(&dir, "empty.obj", b"v 0 0 0\n");
    assert_eq!(doc.kind(), "file-card");
}
