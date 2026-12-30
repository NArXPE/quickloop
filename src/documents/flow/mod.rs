//! A flowing document: paragraphs and tables wrapped to the window width and scrolled
//! vertically. Word, RTF, ODT, Markdown, contact and calendar cards parse into these blocks
//! and become a [`FlowDocument`]; email bodies (HTML, plain text and RTF) do too, inside the
//! email's own stack. This module lays them out and draws them, decoding pictures when they
//! first scroll into view.
//!
//! Its parts: [`style`] (how runs look), [`labels`] (list numbers and bullets), [`budget`]
//! (the character cap every parser works within) and [`FlowDocument`].
//!
//! The flow is laid out again only when the width or zoom changes. Pictures are named by a
//! key the format understands (a package part, an email's content id) and fetched through
//! a loader the caller passes to [`FlowView::view`].

pub mod budget;
mod document;
pub mod labels;
pub mod style;

pub use budget::{Budget, Flowed, Heading};
pub use document::{FlowDocument, NoPictures, PictureSource};

pub use style::{family_for, hex_color, placeholder, RunStyle, DEFAULT_COLOR, DEFAULT_PT};

use super::pictures::{Picture, Pictures};
use super::rich::{self, Atom};
use super::Host;
use super::{theme::Palette, Align, Color, Frame, Item, Measure, Rect, Size, Steps, TextStyle, Viewport};

/// Table cell padding at 96 dpi.
const CELL_PAD: i32 = 5;

// ---------------------------------------------------------------------------------------------
// The parsed document.

pub enum Block {
    Para(Para),
    Table(Table),
    /// A horizontal line across the column (HTML `<hr>`).
    Rule,
}

#[derive(Default)]
pub struct Para {
    pub inlines: Vec<Inline>,
    pub align: Align,
    /// Left indent, hanging indent, space before and after, all in twips.
    pub indent: i32,
    pub hanging: i32,
    pub before: i32,
    pub after: i32,
    /// List label ("•", "2.", "a)") and its style.
    pub label: Option<(String, RunStyle)>,
    /// Style of the paragraph mark: sets an empty paragraph's height.
    pub mark: RunStyle,
}

pub enum Inline {
    Text(String, RunStyle),
    Break,
    /// A picture, drawn `w` x `h` (96-dpi px). `key` is `None` if the link is broken.
    Picture {
        key: Option<String>,
        w: i32,
        h: i32,
    },
    /// Something not rendered: a labelled box.
    Placeholder {
        label: &'static str,
        w: i32,
        h: i32,
    },
}

pub struct Table {
    /// Grid column widths in twips (may be empty: equal shares).
    pub grid: Vec<i32>,
    pub rows: Vec<Vec<Cell>>,
    /// Draw cell borders (docx always; HTML when the table asks for them).
    pub borders: bool,
}

pub struct Cell {
    pub span: usize,
    pub shade: Option<Color>,
    pub blocks: Vec<Block>,
}

// ---------------------------------------------------------------------------------------------
// Layout: the flow in content coordinates, redone when the width or zoom changes. It is built
// a block at a time: the first view lays out what it shows, and later views carry on, so a
// long document opens as fast as a short one.

/// Width of the outline panel at 96 dpi, zoom 1, and its padding.
/// Its text size does not zoom with the content.
const OUTLINE_W: i32 = 220;
const OUTLINE_PAD: i32 = 8;
const OUTLINE_PT: i32 = 12;

struct Layout {
    width: i32,
    factor: f32,
    items: Vec<Placed>,
    /// The y each laid-out block started at, indexed like the blocks.
    starts: Vec<i32>,
    /// The first block not laid out yet, the y it starts from and the space after the block
    /// above it.
    next: usize,
    y: i32,
    prev_after: i32,
}

/// How long a view spends laying out blocks it doesn't show, while the rest is still to do.
const LAYOUT_SLICE: std::time::Duration = std::time::Duration::from_millis(12);

enum Placed {
    Item(Item),
    Picture { rect: Rect, key: String },
    Placeholder { rect: Rect, label: &'static str },
}

impl Placed {
    fn rect(&self) -> Rect {
        match self {
            Placed::Item(Item::Fill { rect, .. } | Item::Text { rect, .. } | Item::Bitmap { rect, .. } | Item::Shape { rect, .. }) => *rect,
            Placed::Picture { rect, .. } | Placed::Placeholder { rect, .. } => *rect,
        }
    }
}

struct Flow<'a> {
    factor: f32,
    pal: &'a Palette,
    m: &'a dyn Measure,
    out: Vec<Placed>,
}

impl Flow<'_> {
    /// Twips (1/1440 inch) to device pixels.
    fn tw(&self, twips: i32) -> i32 {
        (twips as f32 / 15.0 * self.factor).round() as i32
    }

    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.factor).round() as i32
    }

    /// Lays out `blocks` in a column at `x`, `width` wide, from `y`. Returns the y below them.
    fn blocks(&mut self, blocks: &[Block], x: i32, mut y: i32, width: i32) -> i32 {
        let mut prev_after = 0;
        for b in blocks {
            (y, prev_after) = self.block(b, x, y, width, prev_after);
        }
        y
    }

    /// Lays out one block below `y`, where the block above left `prev_after` of space after it.
    /// Returns the y below it and its own space after.
    fn block(&mut self, b: &Block, x: i32, mut y: i32, width: i32, prev_after: i32) -> (i32, i32) {
        match b {
            Block::Para(p) => {
                // Like Word, the larger of the space after and the space before applies.
                let before = self.tw(p.before);
                y += before.max(prev_after) - prev_after;
                y = self.para(p, x, y, width);
                let after = self.tw(p.after);
                (y + after, after)
            }
            Block::Table(t) => (self.table(t, x, y, width) + self.px(6), 0),
            Block::Rule => {
                let gap = self.px(6);
                self.out.push(Placed::Item(Item::Fill { rect: Rect::new(x, y + gap, width, self.px(1).max(1)), color: self.pal.rule }));
                (y + 2 * gap + 1, 0)
            }
        }
    }

    fn para(&mut self, p: &Para, x: i32, y: i32, width: i32) -> i32 {
        let indent = self.tw(p.indent).min(width - 1).max(0);
        let col_x = x + indent;
        let col_w = (width - indent).max(1);
        // Inline objects never overflow the column: scale them down keeping aspect.
        let fit = |w: i32, h: i32| {
            let (w, h) = (self.px(w).max(1), self.px(h).max(1));
            if w > col_w {
                (col_w, ((h as i64 * col_w as i64) / w as i64).max(1) as i32)
            } else {
                (w, h)
            }
        };
        let atoms: Vec<Atom> = p
            .inlines
            .iter()
            .enumerate()
            .map(|(i, inl)| match inl {
                Inline::Text(t, s) => Atom::Text(t.clone(), s.text_style_in(self.factor, self.pal.text)),
                Inline::Break => Atom::Break,
                Inline::Picture { w, h, .. } | Inline::Placeholder { w, h, .. } => {
                    let (w, h) = fit(*w, *h);
                    Atom::Box { w, h, id: i }
                }
            })
            .collect();
        let empty = p.mark.text_style_in(self.factor, self.pal.text);
        let lines = rich::layout(&atoms, col_w, &empty, self.m);

        if let (Some((label, style)), Some(first)) = (&p.label, lines.first()) {
            let style = style.text_style_in(self.factor, self.pal.text);
            let lh = self.m.line_height(&style);
            let lx = (col_x - self.tw(p.hanging)).max(x);
            let lw = self.m.text_width(label, &style);
            let rect = Rect::new(lx, y + (first.height - lh).max(0), lw, lh);
            self.out.push(Placed::Item(Item::Text { rect, text: label.clone(), style }));
        }

        let mut items = Vec::new();
        let mut boxes = Vec::new();
        let end = rich::emit(&lines, col_x, y, col_w, p.align, &mut items, |rect, id| boxes.push((rect, id)));
        self.out.extend(items.into_iter().map(Placed::Item));
        for (rect, id) in boxes {
            self.out.push(match &p.inlines[id] {
                Inline::Picture { key: Some(key), .. } => Placed::Picture { rect, key: key.clone() },
                Inline::Picture { key: None, .. } => Placed::Placeholder { rect, label: crate::i18n::t("flow.picture") },
                Inline::Placeholder { label, .. } => Placed::Placeholder { rect, label },
                _ => continue,
            });
        }
        end
    }

    fn table(&mut self, t: &Table, x: i32, y: i32, width: i32) -> i32 {
        let ncols = t.rows.iter().map(|r| r.iter().map(|c| c.span).sum::<usize>()).max().unwrap_or(0);
        if ncols == 0 {
            return y;
        }
        // Column widths: the grid's, scaled down to fit; equal shares if it has none.
        let mut cols: Vec<i32> = (0..ncols).map(|i| t.grid.get(i).copied().unwrap_or(0).max(0)).collect();
        let total: i32 = cols.iter().sum();
        if total == 0 || cols.contains(&0) {
            cols = vec![width / ncols as i32; ncols];
        } else {
            let px_total = self.tw(total).max(1);
            let target = px_total.min(width);
            let mut acc = 0;
            let mut prev = 0;
            for w in cols.iter_mut() {
                acc += *w as i64;
                let edge = (acc * target as i64 / total as i64) as i32;
                *w = edge - prev;
                prev = edge;
            }
        }
        let pad = if t.borders { self.px(CELL_PAD).max(1) } else { self.px(2) };
        let mut row_y = y;
        for row in &t.rows {
            let mut cells = Vec::new();
            let mut cx = x;
            let mut col = 0;
            let mut row_h = if t.borders { 2 * pad + self.px(12) } else { 0 };
            let mark = self.out.len();
            for cell in row {
                let w: i32 = cols[col.min(ncols)..(col + cell.span).min(ncols)].iter().sum();
                let bottom = self.blocks(&cell.blocks, cx + pad, row_y + pad, (w - 2 * pad).max(1));
                row_h = row_h.max(bottom - row_y + pad);
                cells.push((cx, w, cell.shade));
                cx += w;
                col += cell.span;
            }
            let content: Vec<Placed> = self.out.drain(mark..).collect();
            for (cx, w, shade) in &cells {
                if let Some(color) = shade {
                    self.out.push(Placed::Item(Item::Fill { rect: Rect::new(*cx, row_y, *w, row_h), color: *color }));
                }
            }
            self.out.extend(content);
            if t.borders {
                for (cx, w, _) in &cells {
                    let b = |rect| Placed::Item(Item::Fill { rect, color: self.pal.border });
                    self.out.push(b(Rect::new(*cx, row_y, *w + 1, 1)));
                    self.out.push(b(Rect::new(*cx, row_y + row_h, *w + 1, 1)));
                    self.out.push(b(Rect::new(*cx, row_y, 1, row_h + 1)));
                    self.out.push(b(Rect::new(cx + w, row_y, 1, row_h + 1)));
                }
            }
            row_y += row_h;
        }
        row_y + if t.borders { 1 } else { 0 }
    }
}

// ---------------------------------------------------------------------------------------------
// The view.

/// Blocks laid out and drawn in `pal`'s colours (its paper under them, and under pictures
/// with see-through parts), with margins around the flow.
pub struct FlowView {
    blocks: Vec<Block>,
    pal: Palette,
    /// Margins at 96 dpi, zoom 1.
    margin_x: i32,
    margin_y: i32,
    pictures: Pictures,
    layout: Option<Layout>,
    /// Viewed before: later views spend a time slice on the layout still to do.
    viewed: bool,
    /// Headings listed by the outline panel (Markdown).
    headings: Vec<Heading>,
    /// The outline panel is shown.
    outline: bool,
}

/// Geometry of the outline panel's rows, shared by drawing and hit tests.
struct OutlineRows<'a> {
    headings: &'a [Heading],
    panel_w: i32,
    style: TextStyle,
    lh: i32,
    pad: i32,
    height: i32,
}

impl<'a> OutlineRows<'a> {
    fn new(headings: &'a [Heading], vp: &Viewport, m: &dyn Measure, panel_w: i32, style: TextStyle) -> Self {
        let lh = m.line_height(&style).max(1);
        OutlineRows { headings, panel_w, style, lh, pad: vp.zoomed(1.0).px(OUTLINE_PAD), height: vp.height }
    }

    /// How many rows fit above the window's bottom edge.
    fn count(&self) -> usize {
        let fit = (self.height - self.pad).max(0) / self.lh;
        self.headings.len().min(fit as usize)
    }

    fn rect(&self, vp: &Viewport, i: usize, level: u8) -> Rect {
        let x = self.pad + vp.zoomed(1.0).px((level.saturating_sub(1) as i32) * 12);
        let y = self.pad + i as i32 * self.lh;
        Rect::new(x, y, (self.panel_w - x - self.pad).max(0), self.lh)
    }
}

impl FlowView {
    /// `bg` wakes the window as pictures finish decoding.
    pub fn new(blocks: Vec<Block>, pal: Palette, margin_x: i32, margin_y: i32, bg: Host) -> Self {
        FlowView { blocks, pal, margin_x, margin_y, pictures: Pictures::new(bg), layout: None, viewed: false, headings: Vec::new(), outline: false }
    }

    /// The headings the outline lists; empty for documents without an outline.
    pub fn set_headings(&mut self, headings: Vec<Heading>) {
        if headings.is_empty() {
            self.outline = false;
        }
        self.headings = headings;
    }

    /// Shows or hides the outline panel. False when there are no headings to list.
    pub fn toggle_outline(&mut self) -> bool {
        if self.headings.is_empty() {
            return false;
        }
        self.outline = !self.outline;
        true
    }

    /// The palette it is drawn in.
    pub fn palette(&self) -> Palette {
        self.pal
    }

    /// Draws in `pal` from now on, with new `blocks` if given (parsed again in its colours).
    /// The layout and decoded pictures go: both hold the old colours.
    pub fn restyle(&mut self, pal: Palette, blocks: Option<Vec<Block>>) {
        self.pal = pal;
        if let Some(b) = blocks {
            self.blocks = b;
        }
        self.layout = None;
        self.viewed = false;
        self.pictures.clear();
    }

    /// The layout at `vp`'s width and zoom, carried on until it reaches `until_y` and block
    /// `until_block` (or the end), then for up to `slice` more.
    fn layout(&mut self, vp: &Viewport, m: &dyn Measure, until_y: i32, until_block: usize, slice: Option<std::time::Duration>) -> &Layout {
        let factor = vp.factor();
        let fresh = matches!(&self.layout, Some(l) if l.width == vp.width && l.factor == factor);
        if !fresh {
            self.pictures.clear();
            self.layout = Some(Layout { width: vp.width, factor, items: Vec::new(), starts: Vec::new(), next: 0, y: vp.px(self.margin_y), prev_after: 0 });
        }
        let l = self.layout.as_mut().expect("set above");
        if l.next < self.blocks.len() {
            let mx = vp.px(self.margin_x);
            let width = (vp.width - 2 * mx).max(1);
            let mut flow = Flow { factor, pal: &self.pal, m, out: std::mem::take(&mut l.items) };
            let started = std::time::Instant::now();
            while let Some(b) = self.blocks.get(l.next) {
                let more_time = slice.is_some_and(|s| started.elapsed() < s);
                let forced = until_block != usize::MAX && l.next <= until_block;
                if !forced && l.y >= until_y && !more_time {
                    break;
                }
                l.starts.push(l.y);
                (l.y, l.prev_after) = flow.block(b, mx, l.y, width, l.prev_after);
                l.next += 1;
            }
            l.items = flow.out;
        }
        self.layout.as_ref().expect("set above")
    }

    /// The y where block `block` starts, laying out up to it if needed.
    fn block_y(&mut self, vp: &Viewport, m: &dyn Measure, block: usize) -> i32 {
        let l = self.layout(vp, m, 0, block, None);
        l.starts.get(block).copied().unwrap_or(0)
    }

    /// Height of the laid-out flow, or a guess from the blocks done so far.
    fn extent(&self, vp: &Viewport) -> i32 {
        let l = self.layout.as_ref().expect("laid out first");
        let bottom = if l.next >= self.blocks.len() || l.next == 0 {
            l.y
        } else {
            (l.y as i64 * self.blocks.len() as i64 / l.next as i64).min(i32::MAX as i64 / 2) as i32
        };
        bottom + vp.px(self.margin_y)
    }

    /// True while part of the flow is still to be laid out: views carry on with it.
    pub fn busy(&self) -> bool {
        self.layout.as_ref().is_some_and(|l| l.next < self.blocks.len())
    }

    /// Height of the whole flow at `vp`'s width and zoom (lays all of it out).
    pub fn height(&mut self, vp: &Viewport, m: &dyn Measure) -> i32 {
        self.layout(vp, m, i32::MAX, usize::MAX, None);
        self.extent(vp)
    }

    /// Height so far, laying out only down to `until_y`: a guess from the blocks done until
    /// [`busy`](Self::busy) is false. For a flow inside another document (an email body) whose
    /// sections below depend on it; its views lay out the rest a time slice at a time.
    pub fn height_so_far(&mut self, vp: &Viewport, m: &dyn Measure, until_y: i32) -> i32 {
        self.layout(vp, m, until_y, usize::MAX, None);
        self.extent(vp)
    }

    /// Width of the outline panel in `vp`, 0 when hidden. The content is laid out at the
    /// same width and position in text-only views too, so selection and copy line up.
    fn panel_width(&self, vp: &Viewport) -> i32 {
        if self.outline && !self.headings.is_empty() {
            vp.zoomed(1.0).px(OUTLINE_W).min((vp.width / 2).max(1))
        } else {
            0
        }
    }

    fn content_vp(&self, vp: &Viewport) -> Viewport {
        Viewport { width: (vp.width - self.panel_width(vp)).max(1), ..*vp }
    }

    fn outline_rows<'a>(&'a self, vp: &Viewport, m: &dyn Measure, panel_w: i32) -> OutlineRows<'a> {
        let style = TextStyle::sized(vp.zoomed(1.0).px(OUTLINE_PT)).colored(self.pal.text);
        OutlineRows::new(&self.headings, vp, m, panel_w, style)
    }

    // shortcut: the outline lists only the headings that fit the window height; add panel
    // scrolling (Preview wheel/keys and an offset here) when many headings need the rest.
    fn draw_outline(&self, f: &mut Frame, vp: &Viewport, panel_w: i32, m: &dyn Measure) {
        let ui = vp.zoomed(1.0);
        f.fill(Rect::new(0, 0, panel_w, vp.height), self.pal.panel);
        let edge = ui.px(1).max(1);
        f.fill(Rect::new(panel_w - edge, 0, edge, vp.height), self.pal.edge);
        let rows = self.outline_rows(vp, m, panel_w);
        for (i, h) in self.headings.iter().take(rows.count()).enumerate() {
            let rect = rows.rect(vp, i, h.level);
            if rect.w > 0 {
                f.text(rect, h.title.clone(), rows.style);
            }
        }
    }

    fn outline_hit(&self, vp: &Viewport, m: &dyn Measure, x: i32, y: i32) -> Option<usize> {
        let panel_w = self.panel_width(vp);
        if vp.text_only || panel_w == 0 {
            return None;
        }
        let rows = self.outline_rows(vp, m, panel_w);
        let i = (0..rows.count()).find(|&i| {
            let r = rows.rect(vp, i, self.headings[i].level);
            r.w > 0 && r.x <= x && x < r.x + r.w && r.y <= y && y < r.y + r.h
        })?;
        self.headings.get(i).map(|h| h.block)
    }

    /// A click on an outline entry: the viewport scrolled to that heading's block.
    pub fn outline_click(&mut self, vp: &Viewport, m: &dyn Measure, x: i32, y: i32) -> Option<Viewport> {
        let block = self.outline_hit(vp, m, x, y)?;
        let content = self.content_vp(vp);
        let top = self.block_y(&content, m, block);
        Some(Viewport { scroll_y: top, ..*vp })
    }

    /// Whether a click at (`x`, `y`) is on an outline entry.
    pub fn outline_clickable(&self, vp: &Viewport, m: &dyn Measure, x: i32, y: i32) -> bool {
        self.outline_hit(vp, m, x, y).is_some()
    }

    /// What is visible in `vp`. `load` returns the encoded bytes of a picture by key.
    pub fn view(&mut self, vp: &Viewport, m: &dyn Measure, load: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Frame {
        let panel_w = self.panel_width(vp);
        let content = self.content_vp(vp);
        // Lay out what is shown and a screen more; a view near the guessed end (the End key)
        // lays out everything so it lands on the real end.
        let ahead = content.scroll_y.saturating_add(content.height.saturating_mul(2));
        let started = std::mem::replace(&mut self.viewed, true);
        self.layout(&content, m, ahead, usize::MAX, started.then_some(LAYOUT_SLICE));
        if self.busy() && content.scroll_y.saturating_add(content.height) >= self.extent(&content) - content.height {
            self.layout(&content, m, i32::MAX, usize::MAX, None);
        }
        let height = self.extent(&content);
        let mut f = Frame::new(self.pal.paper, Size { width: vp.width, height }, Steps::for_viewport(vp));
        let label_style = RunStyle { size_pt: Some(9.0), ..RunStyle::default() }.text_style_in(vp.factor(), self.pal.text);
        let (top, bottom) = (content.scroll_y, content.scroll_y.saturating_add(content.height));
        let shift = |r: Rect| Rect::new(r.x - content.scroll_x, r.y - content.scroll_y, r.w, r.h);
        {
            let FlowView { pictures, layout, pal, .. } = self;
            for p in &layout.as_ref().expect("laid out above").items {
                let r = p.rect();
                if r.bottom() <= top || r.y >= bottom {
                    continue;
                }
                if content.text_only {
                    if let Placed::Item(Item::Text { rect, text, style }) = p {
                        f.items.push(Item::Text { rect: shift(*rect), text: text.clone(), style: *style });
                    }
                    continue;
                }
                match p {
                    Placed::Item(item) => f.items.push(match item.clone() {
                        Item::Fill { rect, color } => Item::Fill { rect: shift(rect), color },
                        Item::Text { rect, text, style } => Item::Text { rect: shift(rect), text, style },
                        Item::Bitmap { rect, bitmap } => Item::Bitmap { rect: shift(rect), bitmap },
                        Item::Shape { rect, shape } => Item::Shape { rect: shift(rect), shape },
                    }),
                    Placed::Picture { rect, key } => {
                        let size = Size { width: rect.w, height: rect.h };
                        match pictures.get(key, size, pal.paper, || load(key)) {
                            Picture::Ready(bitmap) => f.items.push(Item::Bitmap { rect: shift(*rect), bitmap }),
                            Picture::Loading => f.fill(shift(*rect), pal.loading),
                            Picture::Failed => placeholder(&mut f, shift(*rect), crate::i18n::t("flow.picture"), label_style, pal),
                        }
                    }
                    Placed::Placeholder { rect, label } => placeholder(&mut f, shift(*rect), label, label_style, pal),
                }
            }
            if !content.text_only {
                pictures.end_view();
            }
        }
        if panel_w > 0 {
            f.shift(panel_w, 0);
            if !vp.text_only {
                self.draw_outline(&mut f, vp, panel_w, m);
            }
        }
        f
    }
}
