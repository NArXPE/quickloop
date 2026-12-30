# Quickloop implementation progress (working memory)

Source of truth: the agreed plan. This file only records what was built and decisions made
where the plan was ambiguous, so each phase can resume after a context compaction.

## F0 — done (gate approved by user: "no me preguntes por las fases solo avanza")

- qlite v0.3.1 (ce9c6bb) cloned; `upstream` remote kept, `origin` pending user's GitHub repo.
- Renamed to Quickloop everywhere functional; pipe `\\.\pipe\QuickLook.App.Pipe.<SID>` intact.
- `rust-toolchain.toml` pins 1.97.0 (upstream CI pin; clippy clean), `rustfmt.toml` max_width 160.
- CI: linux (fmt/clippy/test), windows MSVC (pdfium verified, build/test/clippy, tar.exe zip),
  audit, publish (needs linux+windows+audit).
- `update::REPO` uses compile-time `QUICKLOOP_REPO` (workflow Build sets `github.repository`);
  local builds default to `NArXPE/quickloop`.
- `NOTICE.md`, updated credits/README/docs/building. MSIX/Store packaging removed.
- Baseline: `docs/dev/BASELINE.md`, data in `bench/2026-12-24-baseline/`, script
  `dist/bench-baseline.ps1`. F0 baseline exe 6,663,680 bytes, idle 2.34 MB, Space median
  42.1 ms, peak private 6.3 MB (light corpus 43 files, no Office on this PC).
- Windows test adaptations: 3 archive_copy_out tests cfg(not(windows)); shown_file pin before
  overwrite; markdown drop doc; update test holds pdfium.dll with share_mode 0; file_safety
  normalises CRLF. Tests also added for safe_name characters.

## F1 — implemented, verified, proceeding (user waived per-phase OK prompts)

Settings added (src/settings.rs, DEFAULT_FILE, FIELDS):
- `[view]`: `backdrop = "opaque"|"mica"|"acrylic"`, `word_wrap = true`, `line_numbers = false`.
- `[general]`: `auto_close_holding = true`, `close_on_lost_focus = false`,
  `focus_window_on_open = false`, `topmost = true`, `auto_reload = false`.
- `[filter]`: `mode = "off"|"allow"|"block"`, `allow = []`, `block = []`.
- Changes: `Change::WordWrap`, `Change::LineNumbers` (WM_COPYDATA save_message/parse_save).
Shortcuts (src/hotkey.rs + src/win/viewer.rs): F11 fullscreen (saves style/rect, hides caption),
Ctrl+0 zoom reset, Alt+Z word wrap, Alt+L line numbers (persisted via Change); PgUp/PgDn/Home/
End/T already existed. NOACTIVATE default kept.
TextDocument: word_wrap/line_numbers fields, gutter with cached logical line numbers, Document
trait set_word_wrap/set_line_numbers defaults; OpenContext carries both.
Viewer: settings-driven topmost (creation exstyle + raise), focus_window_on_open, close_on_lost_focus
(WM_ACTIVATE), auto_reload watch for live previews (pinned always watched), Mica/Acrylic via
DwmSetWindowAttribute 38 + DwmExtendFrameIntoClientArea + paint_over_backdrop (opaque fallback,
off in high contrast), light/dark app+tray icons (assets/quickloop-dark.ico generated with
PowerShell, resource id 3), right-click preview menu Copy path / Open with... / Run (Run only
for programs/scripts with yes/no confirm; Helper SHELL_OPEN message validated like OPEN_FILE),
tray toggle "Previsualizar con Quickloop en el Explorador" (HKCU Classes * and Directory).
Helper: PreviewKeyReleased{held_ms} hook event (ignores auto-repeat while held), auto close at
>=750 ms when auto_close_holding; extension_allowed filter applied in Helper.previews.
Settings window: General tab "Window and behaviour" (7 new checkboxes + Backdrop combo) and
Advanced tab "Extension filter" (mode combo + allow/block edits, user window only); window
height 700; admin window tri-state for new bools/backdrop. Filter lists file-only/admin-hidden.
Docs: README shortcuts, docs/settings.md updated.

F1 verification so far: fmt 0, clippy Windows+Linux 0, cargo test 1218 passed/0 failed/89 targets,
release build 6,708,224 bytes. Sampled bench after F1 on 4 files: within noise/no regression
(helper 2.36 MB). High-contrast check added to backdrop (opaque in high contrast). Final state:
1218+ tests passed later; release 6,708,224 bytes at F1.

## F2 — i18n (implemented; core UI migrated)

- `src/i18n.rs` + `src/locales/en.conf` / `es.conf` (include_str!, key=text, {0} args),
  `Language::{System,English,Spanish}`, `[general] language`, system resolution via
  GetUserDefaultUILanguage (Spanish primary 0x0A else English).
- Migrated: tray (tips/menu/labels), helper notices, title bar & pin hints, shown window title,
  viewer context menu/Run confirm, settings window tabs/OK/Cancel/Apply/Open settings file,
  language/backdrop selectors. Settings window detailed labels/notes and document error/card
  strings are NOT yet all in the catalogue (pending; documented in docs/settings.md).
- Tests in i18n module: key parity, placeholder parity, used keys exist, formatting/language.

## F3 — web documents (implemented native, ADR-001)

- `docs/dev/adr-001-web-engine.md`: native renderer chosen over WebView2 (sandbox zero-capacity,
  +100 MB, attack surface); HTML/MHTML/.url/CHM reuse `mail::html::blocks`.
- `src/documents/web.rs`: FORMAT "web" (html, htm, mhtml, mht, chm, url) — HTML native flow,
  MHTML multipart base64/quoted-printable extraction, .url link card, CHM name + uncompressed
  HTML heuristic (LZX pages NOT decoded).
- `markdown.rs`: frontmatter stripped, MDX imports/JSX stripped, AsciiDoc (headings/links) and
  reStructuredText (underlined headings) basic conversion; extensions md/markdown/mdown/mkd/
  mkdn/mdx/adoc/asciidoc/rst. No interactive TOC (Ctrl+Shift+L not implemented), Mermaid remains
  code block text.
- `svg.rs`: .svgz gunzip then resvg. Settings switch `web` (off -> source text); README table.
- Tests: tests/web_document.rs (5), markdown extended test, readme_formats.

## F4 — data/forensics/packages (partial breadth, tests green)

- `src/documents/forensic.rs`: FORMAT "forensic" (elf, so, ko, macho, dylib, pf, dmp, lnk,
  winmd, resources, hex, clsid) — ELF/Mach-O header cards, Prefetch header+exe, MDMP/PAGEDU
  dumps, .lnk flags/paths, .winmd PE info, resources fragments, generic hex viewer for `.hex`.
- `src/documents/packages.rs`: FORMAT "package" (asar, lz, pak, cfb, dmg, deb, rpm, ipa, hap,
  appimage, wgt, vsd, vsdx) header cards/listings; cfb crate and zip where applicable.
- RAW extensions expanded (~45, duplicates removed); `.wdseml` added to mail; IPA moved from
  archive to package format; `serde_json` added for glTF (approved in tests/dependencies.rs).
- NOT done in F4: encrypted SQLite password prompt, LiteDB v5, CSV/TSV search, deep
  winmd/CLSID resolution, .vsd/.vsdx content parsing beyond container listing.

## F5 — desktop integration/MSI/release (implemented)

- `docs/file-managers.md`: CLI fallback (`--toggle`, `--switch`, `--close`) recipes for Directory
  Opus, Multi Commander, Total Commander, xplorer²; existing managers untouched.
- `packaging/wix/quickloop.wxs` + `dist/make-msi.ps1`: WiX 3.14.1 (pinned URL + SHA-256
  6ac824e1...3d31) downloaded to target/wix314; per-user MSI into %LOCALAPPDATA%\Quickloop +
  Start menu shortcut, no auto-start. Tested install/smoke/uninstall on this PC: exit 0, files
  placed, dir removed after uninstall.
- `dist/release.ps1`: zip (tar forward slashes) + msi + SHA256SUMS.txt; dry-run OK.
- Workflow windows job builds zip + msi (same artifact), publish attaches both + sums; needs
  linux+windows+audit. README/PRIVACY/docs/building updated.

## F6 — 3D viewer (software renderer instead of wgpu)

- `src/documents/mesh.rs`: FORMAT "mesh" (obj, stl, ply, gltf, glb); CPU rasterizer with
  z-buffer + Lambert flat shading to a Bitmap; click rotates one step, zoom/pan via Preview;
  limits 2M vertices / 1.5M triangles / 256 MB. OBJ, STL ascii+binary, PLY ascii+binary LE,
  glTF data-URI/embedded + GLB. `serde_json` dependency added.
- wgpu not embedded: AppContainer D3D12 unproven + binary/RAM cost; documented in mesh.rs header.
  Orbit drag/grid/fit controls are reduced to click rotation + Preview zoom/pan (pending).
- Settings switch `mesh`, README row, tests/mesh_document.rs (5).

## Final verification (all phases in tree)

- cargo fmt --check: 0; clippy Windows + Linux target: 0; cargo test --workspace: **1237 passed,
  0 failed, 92 targets**; release MSVC exe 6,831,104 bytes SHA-256
  ee10f49e8498903f924b38d8b2b7019d0ae9e583d341507b6a92debe453ae297.
- Final EGM review (docs/dev/egm-audit-2026-12-24.md): 3 Blockers on plan document
  quality (alternatives, deferred decisions, write allowlist), ~18 Major and ~22 Nit; no code
  blocker. Applied fixes: en.conf tray.context_menu translated, Explorer context-menu label
  localized via tray.context_label, serde_json added to THIRD-PARTY-NOTICES.txt, docs/settings.md
  limitations expanded (Markdown >512 KB plain text, no TOC/Mermaid, glTF no textures, 3D
  click-rotate, no roff/http highlight, APK as archive, i18n partial). Re-verified after fixes:
  fmt 0, clippy Windows+Linux 0, 1237 tests passed; release exe hash above.
- Final baseline (bench/2026-12-24-final, same light corpus): idle Helper 2.35 MB (guard 5),
  peak private Space median 6.5 MB (guard 12), key→settled median 40 ms (guard 60), CLI TTFP
  median 12 ms, zip 7,457,762 bytes. No regression >10% vs F0 baseline (helper 2.34→2.35, peak
  6.3→6.5, latency 42.1→40, exe +2.5%).
- Git: committed on `main` and pushed to `origin` https://github.com/NArXPE/quickloop (public;
  `upstream` kept as qlite). Local release builds default `update::REPO` to `NArXPE/quickloop`;
  CI sets `QUICKLOOP_REPO` from `github.repository`. Full report of remaining limitations is in
  docs/settings.md, docs/dev/PROGRESS.md and docs/dev/egm-audit-2026-12-24.md.

## Post-F6 improvements (2026-12-29)

Implemented from the pending list of the 2026-12-24 audit:

- **i18n (F2) completed for the user-facing UI**: Settings and administrator windows, update and
  settings messages, file manager labels, document cards/errors/notices (cards, file card, mesh,
  forensic, packages, web/markdown/flow), archive/listing/show-all, calendar, contact, torrent,
  certificate, program, notebook, doc/docx/odt/rtf, epub, ppt/pptx/odp, image/webp/svg/eps/psd/raw,
  sheet, sqlite, mail, copy-out, hotkey labels/errors, link strip, tray, helper, title bar and
  viewer menus. `en.conf`/`es.conf` now hold 1152 keys each (same order and placeholders); `tf`
  replaces placeholders in one pass (no substitution inside arguments) and expands `\n`; settings
  problems are formatted after the language is resolved; `update.log` keeps its canonical English
  text (`i18n::Message`). New i18n tests: keys used in all `src/` exist, no catalogue key is
  unused, indirect keys exist, no UI file carries a literal duplicating a catalogue value (with a
  documented allowlist for CLI/logs/internal tokens), `tf`/placeholders/newline, and ES checks
  without mutating the global language. CLI output and logs stay in English.
  - Still English (documented in `docs/settings.md`): media playback helpers/errors
    (`media/mod.rs`, `media_pipe.rs`, `win/media.rs`), HEIC/AVIF hints (`win/wic.rs`,
    `win/heif_mf.rs`), trust/signature/container reasons (`win/fonts.rs`, `win/signature.rs`,
    `win/container.rs`, `win/trust.rs`), some OOXML/PDF/shield/icon strings, child-process
    protocol messages (`media_pipe.rs`, `photo_pipe.rs`), and standard X.509 abbreviations.
- **F3 web/Markdown**: web files over 16 MB no longer error; they read at most `MAX_BYTES` and
  show the first part with a note (CHM card shows the real file size). Markdown headings are
  listed in an interactive outline panel (Ctrl+Shift+L; click jumps to the heading) built on the
  lazy flow layout; selection/copy shares the same content geometry when the panel is open;
  `LinkStrip` and archive `Listing` forward `toggle_outline`/`drag` to embedded documents. Tests
  added in `tests/web_document.rs` and `tests/markdown_document.rs` (including selection/copy with
  the outline open and exact `MAX_BYTES`). Remaining limits: Mermaid blocks stay code, CHM LZX
  pages stay unextracted, Markdown > 512 KB stays plain text, and the outline panel shows the
  headings that fit in the window height (no panel scroll yet; commented `shortcut:`).
- **F4 data/forensic/packages**: roff/man/troff and `.http`/`.rest` syntax highlighting (new
  `Flavor::Roff`/`Flavor::Http` in `syntax/code.rs`, extensions in `text.rs`); `.apk` is now an
  Android package card (`packages.rs`) using the mapped file (`map_file`, no full copy in RAM),
  one ZIP scan and directory entries excluded from counts; package tests moved from
  `tests/forensic_document.rs` to `tests/package_document.rs` (plus APK tests); `.clsid` shows up
  to 20 non-empty lines instead of only the first. Remaining limits: encrypted SQLite, LiteDB v5,
  CSV/TSV search are still not supported.
- **F6 3D**: `MeshDocument` supports real orbit drag (`Document::drag`, sensitivity 0.01 rad/px,
  pitch clamped ±1.4) without the click rotation jump (first drag movement cancels the pending
  click step; a plain click still rotates), and draws a subtle ground grid with the existing
  z-buffer. Header says "drag or click to rotate". Tests added in `tests/mesh_document.rs`.
  Remaining limits: no textures/materials, no external `.bin` glTF buffers, and dragging redraws
  the whole CPU scene on every move (can be slow on very large models).
- **Docs**: README (formats, shortcuts, archives/packages), `docs/settings.md` limitations and
  shortcuts, `src/settings.rs` default-file comments.
- **Post-audit fixes (same day)**: applied the four independent EGM-role reviews; see
  `docs/dev/egm-audit-2026-12-29.md` for findings and status.

## Verification (2026-12-29)

- `cargo fmt --all -- --check`: 0.
- `cargo clippy --locked --all-targets -- -D warnings`: 0.
- `cargo test --workspace --locked`: **1264 passed, 0 failed, 93 test binaries**.
- `cargo build --release --locked`: OK.
- Post-fix EGM audits: see `docs/dev/egm-audit-2026-12-29.md`.

