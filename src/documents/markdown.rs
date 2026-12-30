//! Markdown (.md), rendered as a formatted document laid out by [`flow`](super::flow):
//! headings, emphasis, lists and task lists, block quotes, code, tables, rules, links and
//! local pictures. Parsing is CommonMark (pulldown-cmark) with tables, strikethrough and
//! task lists.
//!
//! Pictures load only from files on disk, relative to the document or absolute; nothing is
//! ever fetched from the network, so a web picture shows its description instead. Raw HTML
//! shows its text without the tags.
//!
//! Files over [`MAX_BYTES`], and every .md file while the `markdown` setting is off, open
//! in the plain [`text`](super::text) view instead, whose cost doesn't grow with the file.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use pulldown_cmark::{Alignment, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use super::flow::{labels, Block, Budget, Cell, FlowDocument, Flowed, Heading, Inline, Para, PictureSource, RunStyle, Table};
use super::{
    linked::{Check, Target},
    theme::{self, Palette},
    Align, Color, Document, Family, Format, OpenContext,
};
use crate::i18n;

pub const EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd", "mkdn", "mdx", "adoc", "asciidoc", "rst"];

pub const FORMAT: Format = Format { name: "markdown", extensions: EXTENSIONS, folders: false, open };

/// Larger files show as plain text. The parsed document costs about 10 times the file in
/// RAM (30 for one dense with tables and lists). On David's PC a dense 1 MB file took 180 ms
/// and 40 MB, just over budget, so the cap is 512 KB.
pub const MAX_BYTES: u64 = 512 << 10;
/// A local picture larger than this is not read.
const MAX_PICTURE: u64 = 16 << 20;

/// Body size and the code size, in points.
const BODY_PT: f32 = 11.0;
const CODE_PT: f32 = 10.0;
/// Twips per list or quote level.
const STEP: i32 = 360;
/// Size of a picture whose size can't be read, at 96 dpi.
const DEFAULT_BOX: (i32, i32) = (240, 140);

fn open(path: &Path, ctx: &OpenContext) -> Result<Box<dyn Document>, String> {
    let len = crate::documents::file_access::metadata(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?.len();
    if len > MAX_BYTES {
        return super::text::open_text(path, ctx).map(|d| Box::new(d) as Box<dyn Document>);
    }
    super::link_strip::open(path, ctx, open_checked)
}

/// The file, its picture links judged by `links`.
fn open_checked(path: &Path, ctx: &OpenContext, links: Arc<Check>) -> Result<Box<dyn Document>, String> {
    let bytes = crate::documents::file_access::read(path).map_err(|e| i18n::tf("file.read_failed", &[&e.to_string()]))?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let text = String::from_utf8_lossy(bytes);
    let pal = theme::palette();
    let ext = super::extension(path);
    let flowed = parse(&prepare(&text, &ext), &links, &pal);
    Ok(FlowDocument::plain_boxed("markdown", flowed, pal, LocalPictures { path: path.to_path_buf(), links, ext }, reparse, ctx.host))
}

/// Parses the file again in `pal`'s colours, when the theme changes.
fn reparse(src: &LocalPictures, pal: &Palette) -> Option<Flowed> {
    let bytes = crate::documents::file_access::read(&src.path).ok()?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    Some(parse(&prepare(&String::from_utf8_lossy(bytes), &src.ext), &src.links, pal))
}

/// Frontmatter, MDX and the light AsciiDoc/reStructuredText conversions, into Markdown.
fn prepare(text: &str, ext: &str) -> String {
    let text = strip_frontmatter(text);
    match ext {
        "adoc" | "asciidoc" => asciidoc_to_markdown(&text),
        "rst" => rst_to_markdown(&text),
        "mdx" => mdx_to_markdown(&text),
        _ => text.to_string(),
    }
}

/// Drops a leading `---` ... `---`/`...` YAML frontmatter block.
fn strip_frontmatter(text: &str) -> String {
    let rest = text.strip_prefix("---\r\n").or_else(|| text.strip_prefix("---\n"));
    let Some(rest) = rest else { return text.to_string() };
    for (i, line) in rest.split_inclusive('\n').enumerate() {
        let _ = i;
        let t = line.trim_end_matches(['\r', '\n']);
        if t == "---" || t == "..." {
            return rest[line.len()..].trim_start_matches(['\r', '\n']).to_string();
        }
    }
    text.to_string()
}

/// MDX: imports/exports and JSX tags removed; Markdown left.
fn mdx_to_markdown(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("import ") || t.starts_with("export ") {
            continue;
        }
        let mut rest = line;
        while let Some(lt) = rest.find('<') {
            let Some(gt) = rest[lt..].find('>') else { break };
            let tag = &rest[lt + 1..lt + gt];
            let jsx = tag.starts_with('/') || tag.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            if jsx {
                out.push_str(&rest[..lt]);
                rest = &rest[lt + gt + 1..];
            } else {
                out.push_str(&rest[..lt + gt + 1]);
                rest = &rest[lt + gt + 1..];
            }
        }
        out.push_str(rest);
        out.push('\n');
    }
    out
}

/// AsciiDoc basics: headings (`=`, `==`...), links (`url[text]`), attributes and block
/// directives skipped; the rest is Markdown-compatible enough for the same renderer.
fn asciidoc_to_markdown(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with(':') && t.contains(':') && !t.starts_with("::") {
            continue;
        }
        if t.starts_with("[source") || t.starts_with("----") || t == "...." {
            continue;
        }
        let level = t.chars().take_while(|c| *c == '=').count();
        if level > 0 && level <= 6 && t.as_bytes().get(level) == Some(&b' ') {
            out.push_str(&"#".repeat(level));
            out.push(' ');
            out.push_str(&t[level + 1..]);
            out.push('\n');
            continue;
        }
        // link[text] -> [text](link); https://x[text]
        let mut l = line.to_string();
        if let Some(bracket) = l.find('[') {
            let before = &l[..bracket];
            let start = before.rfind(|c: char| c.is_whitespace()).map_or(0, |i| i + 1);
            let url = before[start..].to_string();
            if (url.starts_with("http://") || url.starts_with("https://")) && l[bracket..].contains(']') {
                let close = l[bracket..].find(']').unwrap_or(0);
                let label = l[bracket + 1..bracket + close].to_string();
                l.replace_range(start..bracket + close + 1, &format!("[{label}]({url})"));
            }
        }
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// reStructuredText basics: underlined headings become Markdown headings; directives and
/// overline rules skipped; the rest goes through Markdown.
fn rst_to_markdown(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    let is_rule = |s: &str| {
        let t = s.trim();
        t.len() >= 3 && t.chars().next().is_some_and(|c| "=-~^\"'`#*+".contains(c)) && t.chars().all(|c| c == t.chars().next().unwrap())
    };
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim();
        if t.starts_with(".. ") {
            i += 1;
            continue;
        }
        let next_rule = lines.get(i + 1).is_some_and(|n| is_rule(n) && n.trim().len() >= t.len().max(3));
        if !t.is_empty() && next_rule {
            let ch = lines[i + 1].trim().chars().next().unwrap_or('=');
            let level = match ch {
                '=' => 1,
                '-' => 2,
                '~' => 3,
                '^' => 4,
                _ => 2,
            };
            out.push_str(&"#".repeat(level));
            out.push(' ');
            out.push_str(t);
            out.push('\n');
            i += 2;
            continue;
        }
        if is_rule(line) && i > 0 && !lines[i - 1].trim().is_empty() && lines.get(i + 1).is_some_and(|n| is_rule(n)) {
            // Overline: the title line follows; skip the overline.
            i += 1;
            continue;
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }
    out
}

/// Pictures named by their path on disk (links judged when parsed), and the file itself, to
/// parse again in the other theme's colours.
struct LocalPictures {
    path: PathBuf,
    links: Arc<Check>,
    ext: String,
}

impl PictureSource for LocalPictures {
    fn load(&mut self, key: &str) -> Option<Vec<u8>> {
        read_picture(&self.links, Path::new(key))
    }
}

/// A picture `links` led to, if it is not too big to read.
pub(crate) fn read_picture(links: &Check, path: &Path) -> Option<Vec<u8>> {
    links.read_picture(path, MAX_PICTURE)
}

// ---------------------------------------------------------------------------------------------
// Parsing.

/// Markdown text into flow blocks, links, quotes and code in `pal`'s colours. `links` judges
/// picture links (and notes the servers it skips).
pub fn parse(text: &str, links: &Arc<Check>, pal: &Palette) -> Flowed {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut b = Builder { checks: Some(links.clone()), pal: *pal, ..Builder::default() };
    for ev in Parser::new_ext(text, opts) {
        if b.budget.spent() {
            break;
        }
        b.event(ev);
    }
    b.flush();
    let headings = std::mem::take(&mut b.headings);
    let blocks = b.out.pop().map(|c| c.blocks).unwrap_or_default();
    let mut flowed = b.budget.finish_in(blocks, pal);
    flowed.headings = headings;
    flowed
}

/// A list being built: ordered lists count from their start.
struct List {
    next: Option<u64>,
}

/// Blocks being collected: the document, a table cell, or a code block's box.
#[derive(Default)]
struct Container {
    blocks: Vec<Block>,
}

struct TableBuild {
    aligns: Vec<Alignment>,
    rows: Vec<Vec<Cell>>,
    head: bool,
}

#[derive(Default)]
struct Builder {
    /// Judges picture links.
    checks: Option<Arc<Check>>,
    pal: Palette,
    budget: Budget,
    out: Vec<Container>,
    /// The paragraph being filled.
    cur: Option<Para>,
    lists: Vec<List>,
    quote: i32,
    /// A list item's label, waiting for the item's first paragraph.
    label: Option<String>,
    /// Item paragraphs in a tight list sit closer together.
    tight: bool,
    bold: u32,
    italic: u32,
    strike: u32,
    links: u32,
    heading: Option<HeadingLevel>,
    /// Plain text of the heading being parsed, for the outline.
    heading_title: Option<String>,
    headings: Vec<Heading>,
    /// Inside a picture: its text is the description, kept here.
    image: Option<(String, String)>,
    code: Option<String>,
    tables: Vec<TableBuild>,
    /// Alignment of the cell being filled.
    cell_align: Align,
}

impl Builder {
    fn blocks(&mut self) -> &mut Vec<Block> {
        if self.out.is_empty() {
            self.out.push(Container::default());
        }
        &mut self.out.last_mut().expect("pushed").blocks
    }

    fn run(&self) -> RunStyle {
        let mut r = RunStyle { size_pt: Some(BODY_PT), ..RunStyle::default() };
        if let Some(h) = self.heading {
            r.bold = Some(true);
            r.size_pt = Some(match h {
                HeadingLevel::H1 => 20.0,
                HeadingLevel::H2 => 16.0,
                HeadingLevel::H3 => 13.5,
                HeadingLevel::H4 => 12.0,
                HeadingLevel::H5 => 11.0,
                HeadingLevel::H6 => 10.0,
            });
            if h == HeadingLevel::H6 {
                r.color = Some(self.pal.muted);
            }
        }
        if self.bold > 0 || self.tables.last().is_some_and(|t| t.head) {
            r.bold = Some(true);
        }
        if self.italic > 0 {
            r.italic = Some(true);
        }
        if self.quote > 0 || self.strike > 0 {
            r.color = Some(self.pal.muted);
        }
        if self.links > 0 {
            r.color = Some(self.pal.link);
            r.underline = Some(true);
        }
        r
    }

    /// The paragraph to add inline content to, opened if there is none (a tight list item's
    /// text comes without a paragraph).
    fn para(&mut self) -> &mut Para {
        if self.cur.is_none() {
            let depth = self.lists.len() as i32 + self.quote;
            let after = if self.heading.is_some() {
                120
            } else if self.tight && !self.lists.is_empty() {
                40
            } else {
                160
            };
            let mut p = Para {
                indent: depth * STEP,
                after,
                before: if self.heading.is_some() { 240 } else { 0 },
                mark: self.run(),
                align: self.cell_align,
                ..Para::default()
            };
            if let Some(label) = self.label.take() {
                p.hanging = STEP;
                p.label = Some((label, RunStyle { size_pt: Some(BODY_PT), ..RunStyle::default() }));
            }
            self.cur = Some(p);
        }
        self.cur.as_mut().expect("set above")
    }

    fn text(&mut self, s: &str, style: RunStyle) {
        let s = self.budget.text(s);
        if s.is_empty() {
            return;
        }
        if let Some(title) = self.heading_title.as_mut() {
            title.push_str(s);
        }
        let p = self.para();
        match p.inlines.last_mut() {
            Some(Inline::Text(t, st)) if *st == style => t.push_str(s),
            _ => p.inlines.push(Inline::Text(s.to_string(), style)),
        }
    }

    fn flush(&mut self) {
        if let Some(p) = self.cur.take() {
            self.blocks().push(Block::Para(p));
        }
    }

    fn event(&mut self, ev: Event) {
        if let Some((_, alt)) = self.image.as_mut() {
            match ev {
                Event::End(TagEnd::Image) => self.end_image(),
                Event::Text(t) | Event::Code(t) => alt.push_str(&t),
                _ => {}
            }
            return;
        }
        if let Some(code) = self.code.as_mut() {
            match ev {
                Event::End(TagEnd::CodeBlock) => self.end_code(),
                Event::Text(t) => code.push_str(&t),
                _ => {}
            }
            return;
        }
        match ev {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => self.text(&t, self.run()),
            Event::Code(t) => {
                let style = RunStyle { family: Some(Family::Mono), size_pt: Some(CODE_PT), color: Some(self.pal.code), ..self.run() };
                self.text(&t, style);
            }
            Event::InlineMath(t) | Event::DisplayMath(t) => self.text(&t, self.run()),
            Event::Html(h) | Event::InlineHtml(h) => self.html(&h),
            Event::FootnoteReference(r) => self.text(&format!("[{r}]"), self.run()),
            Event::SoftBreak => self.text(" ", self.run()),
            Event::HardBreak => self.para().inlines.push(Inline::Break),
            Event::Rule => {
                self.flush();
                self.blocks().push(Block::Rule);
            }
            Event::TaskListMarker(done) => {
                let mark = if done { "\u{2611}" } else { "\u{2610}" };
                match self.cur.as_mut().and_then(|p| p.label.as_mut()) {
                    Some((l, _)) => *l = mark.to_string(),
                    None => self.label = Some(mark.to_string()),
                }
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => self.flush(),
            Tag::Heading { level, .. } => {
                self.flush();
                self.heading = Some(level);
                self.heading_title = Some(String::new());
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quote += 1;
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::HtmlBlock => self.flush(),
            Tag::List(start) => {
                self.flush();
                self.lists.push(List { next: start });
            }
            Tag::Item => {
                self.flush();
                let label = match self.lists.last_mut() {
                    Some(List { next: Some(n) }) => {
                        let l = format!("{n}.");
                        *n += 1;
                        l
                    }
                    _ => labels::depth_bullet(self.lists.len()).to_string(),
                };
                self.label = Some(label);
                self.tight = true;
            }
            Tag::Table(aligns) => {
                self.flush();
                self.tables.push(TableBuild { aligns, rows: Vec::new(), head: false });
            }
            Tag::TableHead => {
                if let Some(t) = self.tables.last_mut() {
                    t.head = true;
                    t.rows.push(Vec::new());
                }
            }
            Tag::TableRow => {
                if let Some(t) = self.tables.last_mut() {
                    t.rows.push(Vec::new());
                }
            }
            Tag::TableCell => {
                let t = self.tables.last().expect("cell inside a table");
                let col = t.rows.last().map_or(0, Vec::len);
                self.cell_align = match t.aligns.get(col) {
                    Some(Alignment::Center) => Align::Center,
                    Some(Alignment::Right) => Align::Right,
                    _ => Align::Left,
                };
                self.out.push(Container::default());
            }
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { .. } => self.links += 1,
            Tag::Image { dest_url, .. } => self.image = Some((dest_url.to_string(), String::new())),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                // A paragraph in a list item means a loose list: full spacing.
                if let Some(p) = self.cur.as_mut().filter(|_| !self.lists.is_empty()) {
                    p.after = 160;
                }
                self.flush();
            }
            TagEnd::Heading(level) => {
                let title = self.heading_title.take().unwrap_or_default().trim().to_string();
                let root = self.out.len() <= 1;
                let before = self.blocks().len();
                self.flush();
                if root && !title.is_empty() && self.blocks().len() > before {
                    let level = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    };
                    let block = self.blocks().len() - 1;
                    self.headings.push(Heading { level, title, block });
                }
                self.heading = None;
                if matches!(level, HeadingLevel::H1 | HeadingLevel::H2) {
                    self.blocks().push(Block::Rule);
                }
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quote -= 1;
            }
            TagEnd::HtmlBlock | TagEnd::Item => self.flush(),
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                if self.lists.is_empty() {
                    self.tight = false;
                    // A whole list's space after, below its last (tight) item.
                    if let Some(Block::Para(p)) = self.blocks().last_mut() {
                        p.after = p.after.max(160);
                    }
                }
            }
            TagEnd::TableCell => {
                self.flush();
                let c = self.out.pop().unwrap_or_default();
                self.cell_align = Align::Left;
                if let Some(row) = self.tables.last_mut().and_then(|t| t.rows.last_mut()) {
                    row.push(Cell { span: 1, shade: None, blocks: c.blocks });
                }
            }
            TagEnd::TableHead => {
                if let Some(t) = self.tables.last_mut() {
                    t.head = false;
                    if let Some(head) = t.rows.last_mut() {
                        for c in head.iter_mut() {
                            c.shade = Some(self.pal.code_bg);
                        }
                    }
                }
            }
            TagEnd::Table => {
                if let Some(t) = self.tables.pop() {
                    let rows = t.rows.into_iter().filter(|r| !r.is_empty()).collect();
                    self.blocks().push(Block::Table(Table { grid: Vec::new(), rows, borders: true }));
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => self.links = self.links.saturating_sub(1),
            _ => {}
        }
    }

    /// A code block: its lines in a shaded box across the column.
    fn end_code(&mut self) {
        let code = self.code.take().unwrap_or_default();
        let style = RunStyle { family: Some(Family::Mono), size_pt: Some(CODE_PT), ..RunStyle::default() };
        let cell = code_cell(&self.budget, &code, style, self.pal.code_bg);
        self.blocks().push(Block::Table(Table { grid: Vec::new(), rows: vec![vec![cell]], borders: true }));
    }

    fn end_image(&mut self) {
        let Some((url, alt)) = self.image.take() else { return };
        let target = self.checks.as_ref().map_or(Target::Never, |l| l.resolve(&url));
        let shown = if alt.is_empty() { i18n::t("markdown.picture").to_string() } else { alt };
        let note = match target {
            Target::Open(path) => {
                let (w, h) = self.checks.as_ref().and_then(|l| picture_size(l, &path)).unwrap_or(DEFAULT_BOX);
                self.para().inlines.push(Inline::Picture { key: Some(path.to_string_lossy().into_owned()), w, h });
                return;
            }
            Target::Skipped(server) => i18n::tf("markdown.not_loaded", &[&shown, &server]),
            Target::Never => format!("[{shown}]"),
        };
        let style = RunStyle { italic: Some(true), color: Some(self.pal.muted), ..self.run() };
        self.text(&note, style);
    }

    /// Raw HTML: its text without the tags; `<br>` breaks the line.
    fn html(&mut self, h: &str) {
        let mut rest = h;
        while let Some(lt) = rest.find('<') {
            self.html_text(&rest[..lt]);
            let Some(gt) = rest[lt..].find('>') else {
                rest = "";
                break;
            };
            let tag = rest[lt + 1..lt + gt].trim().to_ascii_lowercase();
            if tag.starts_with("br") {
                self.para().inlines.push(Inline::Break);
            }
            rest = &rest[lt + gt + 1..];
        }
        self.html_text(rest);
    }

    fn html_text(&mut self, s: &str) {
        let collapsed = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            return;
        }
        let lead = if s.starts_with(char::is_whitespace) && self.cur.is_some() { " " } else { "" };
        let tail = if s.ends_with(char::is_whitespace) { " " } else { "" };
        self.text(&format!("{lead}{collapsed}{tail}"), self.run());
    }
}

fn code_cell(budget: &Budget, code: &str, style: RunStyle, shade: Color) -> Cell {
    let mut inlines = Vec::new();
    for (i, line) in code.trim_end_matches('\n').split('\n').enumerate() {
        if i > 0 {
            inlines.push(Inline::Break);
        }
        let line = budget.text(line).replace('\t', "    ");
        if !line.is_empty() {
            inlines.push(Inline::Text(line, style));
        }
    }
    Cell { span: 1, shade: Some(shade), blocks: vec![Block::Para(Para { inlines, mark: style, ..Para::default() })] }
}

/// A picture's size in pixels from its header (PNG, GIF, JPEG, BMP, WebP), without decoding.
fn picture_size(links: &Check, path: &Path) -> Option<(i32, i32)> {
    use std::io::Read;
    let mut head = Vec::new();
    links.open_picture(path).ok()?.take(256 * 1024).read_to_end(&mut head).ok()?;
    let (w, h) = crate::documents::codec::picture::header_size(&head)?;
    Some((w.clamp(1, 20_000) as i32, h.clamp(1, 20_000) as i32))
}
