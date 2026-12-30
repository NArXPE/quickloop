# Settings

## The settings window

Choose **Settings** in the tray menu. The window has tabs for the preview key, theme, window
behaviour, which file types to preview, [other file managers](file-managers.md), a few advanced
switches (including the extension filter), and About (version and updates). Press OK to save;
changes apply at once.

## The settings file

Everything lives in `%APPDATA%\quickloop\settings.toml`. **Open settings file** in the settings window
opens it in your editor. The window only changes the lines you change and keeps your comments.

When you edit the file by hand, most changes apply to the next preview. File types, the preview
key and the file manager switches apply the next time Quickloop starts (tray > **Exit**, then start it
again). A value Quickloop can't read falls back to its default, and the tray says so once.

A new file lists every setting with a comment saying what it does. The main sections:

| Section | What it holds |
|---|---|
| `[types]` | One switch per kind of file. `false` leaves that type alone: Space on it does nothing. |
| `[sheet]` | The most rows (`max_rows`, 5000) and columns (`max_cols`, 60) a spreadsheet or CSV shows. |
| `[view]` | `theme`, whether each kind of preview starts in fill or fit, `backdrop` (`"opaque"`, `"mica"` or `"acrylic"`), and the text preview options `word_wrap` and `line_numbers`. |
| `[general]` | `auto_close_holding` (close the preview on releasing the preview key after holding it 750 ms or more; on by default), `close_on_lost_focus`, `focus_window_on_open`, `topmost` (on by default) and `auto_reload` (reload the live preview when its file changes; off by default, pinned windows always reload). |
| `[filter]` | `mode`: `"off"` (default), `"allow"` or `"block"`, with `allow` and `block` lists of quoted extensions such as `[".txt", ".md"]`. |
| `[media]` | `autoplay`: whether audio and video start playing as soon as the preview opens. `volume`: how loud they play, 0 to 100; the volume slider in a preview sets it, so the next file plays as loud. |
| `[program]` | `hash`: work out a program's or installer's SHA-256 on its card and compare it with a `SHA256SUMS` or `<name>.sha256` file next to it (off by default; it reads the whole file). `virustotal`: a link that opens VirusTotal's page for that hash in the browser (off by default). |
| `[keys]` | `preview`: the key that opens and closes a preview. |
| `[apps]` | [Other file managers](file-managers.md) (experimental). |
| `[security]` | `sandbox`: the preview lock-down. `container`: also run previews in an AppContainer, so a preview can read only the file it shows and can't use the network (on by default; needs `sandbox`). `trusted_servers`: computers pictures in a Markdown or SVG file may load from without asking, like `["fs01", "files.corp.local", "*.corp.local"]`: exact names, `*.corp.local` for a whole domain, and a short name also covers its full name in this computer's own domain; a WebDAV address with a port needs its own entry. See [Security and privacy](security-and-privacy.md). |
| `[updates]` | `check`: the update check when the settings window opens. `channel`: which builds it offers: `"stable"` (releases, the default), `"beta"` (beta builds too) or `"test"` (test builds too). See [Beta and test builds](security-and-privacy.md#beta-and-test-builds). |
| `[window]` | Where the preview was last left. Delete these lines to have it open beside Explorer again. |

On a shared host an administrator can set any of these for everyone, or lock whole sections; see
[Installing on a shared host](shared-host.md#4-settings-for-everyone). Those controls show greyed out
in the settings window.

## Preview key

Space by default. In the settings window, click the key box and press the key you want, such as
Ctrl+Space or F3. In the file it is written as modifiers and one key joined by `+`:

```toml
[keys]
preview = "ctrl+space"
```

Keys the preview already uses (Esc, the arrows, paging, Home/End, P, F, T, F5, F11, Enter,
Ctrl+A, Ctrl+0, Ctrl+C, Alt+Z, Alt+L, Ctrl+Shift+L) can't be chosen.

If QuickLook is running too, both open a preview on Space, and Quickloop tells you once. Giving Quickloop
another key lets you keep both.

## Theme

Follow system, Light or Dark, from the tray menu or `theme` under `[view]` (`"system"`, `"light"`,
`"dark"`). Follow system switches open previews as soon as Windows does.

In dark mode, text, code, CSV, Markdown, calendar, contact, font, program and certificate cards,
folders, plain spreadsheets and email headers go dark. PDF, Word and PowerPoint pages, pictures,
styled spreadsheets and email bodies keep their own colours.

## Fill and fit

Each kind of preview opens either filling the window's width or fitting a whole page or picture in
view. The Fill / Fit button in the preview's title bar, or the F key, switches it and remembers
your choice for that kind of file.

## Wheel turns pages

For PDFs, PowerPoint and OpenDocument slides and multi-page TIFFs, you can make each mouse wheel
notch go to the next or previous page, the way Page Down does in Fit. Tick **Wheel turns pages**
for that kind of file on the General tab, or set it under `[wheel_turns_pages]` (`pdf`, `pptx`,
`tiff`). It's off for all of them unless you turn it on. A page taller than the window (in Fill, or
zoomed in) scrolls a window at a time to its end before the next page, so nothing is skipped.

## Preview shortcuts

Besides the preview key (Space), a preview answers F11 (fullscreen on the current monitor),
Ctrl+0 (zoom back to 100%), Ctrl+wheel (zoom), F (fill/fit), T (page thumbnails), Alt+Z (wrap
long lines in text), Alt+L (line numbers in text), Ctrl+Shift+L (the Markdown heading outline;
click a heading to jump to it), PgUp/PgDn/Home/End, the arrows, P, F5, and
Ctrl+A / Ctrl+C. The Alt+Z and Alt+L choices are saved under `[view]` for later previews.
Right-click in a preview for **Copy path**, **Open with...**, and **Run** (offered for programs
and scripts, with a confirmation).

## Window behaviour and backdrop

Under `[general]`: `topmost` keeps previews above other windows; `focus_window_on_open` gives a
new preview the keyboard focus (off: Explorer keeps it); `close_on_lost_focus` closes a live
preview when it loses focus; `auto_close_holding` closes it when the preview key is released
after 750 ms or more (a quick tap leaves it open); `auto_reload` reloads a live preview when its
file changes on disk.

`backdrop = "mica"` or `"acrylic"` asks Windows 11 22H2 or later for that window material; older
systems and unsupported layouts stay opaque.

## Extension filter

`[filter] mode = "allow"` previews only the extensions in `allow`; `mode = "block"` previews
everything under `[types]` except the extensions in `block`. Extensions are written without case
and with or without a leading dot. The filter runs on top of `[types]`: Space on a filtered file
does nothing (or closes an open preview), just like a switched-off type.

## Tray and Explorer

The tray icon follows the Windows taskbar's light/dark setting, and preview windows use the
light or dark app icon to match their title bar. **Previsualizar con Quickloop en el Explorador**
in the tray menu adds (or removes) *Previsualizar con Quickloop* to the Explorer context menu for
files and folders, under `HKCU\Software\Classes` (no administrator needed).

## Title bar buttons

Beside minimize, maximize and close, a preview's title bar has Pin (keep it open while you look at
other files, or P), Fill / Fit, and Open, which opens the file in its default app and closes the
preview. Open isn't offered for programs and scripts. Paged files show the page you're on, as
"3 / 12", before the file's name.

A shield showing whether the preview runs in the AppContainer sandbox can be added there too:
tick **Show a shield in each Preview's title bar** on the Advanced tab, or set `shield = true`
under `[security]`. It's off by default; on a shared host an administrator can turn it on for
everyone.

## Language

`[general] language = "system"` follows Windows: Spanish for a Spanish display language,
English for anything else. `"en"` and `"es"` force one. The settings window's General tab has the
same choice; it takes effect for windows and previews opened afterwards (the Helper reloads it
on Apply). Logs stay in English.

## Web, forensic, package and 3D previews

`[types]` also switches `web` (HTML, MHTML, CHM title/uncompressed text, `.url`, rendered
natively without scripts or network), `forensic` (ELF, Mach-O, Prefetch, dumps, `.lnk`, `.winmd`,
`.resources`, `.hex`), `package` (asar, apk, lz, pak, cfb, dmg, deb, rpm, ipa, hap, appimage, wgt,
vsd/vsdx) and `mesh` (OBJ, STL, PLY, glTF/GLB drawn on the CPU with a ground grid; drag or click
rotates, and zoom/pan work as on a picture). AsciiDoc, MDX and reStructuredText preview through
the Markdown renderer; `.wdseml` through the email renderer; camera RAW covers about 45 extensions.
Known limits of these previews: Markdown over 512 KB opens as plain text, Mermaid blocks show as
code, and the heading outline with Ctrl+Shift+L shows the headings that fit in the window height
and jumps on click (it has no scroll of its own yet); CHM compressed pages stay unextracted; web
files over 16 MB show only their first part with a note; glTF/GLB previews draw geometry only (no
textures or external `.bin` buffers) and the 3D view redraws on the CPU while dragging; encrypted
SQLite databases and LiteDB v5 are not decrypted or decoded yet; CSV/TSV has no search box yet.
The interface translation (English and Spanish) covers the tray, helper notices, title bar,
preview notices, document cards and errors, Settings, the administrator window and the link strip;
command-line output and logs stay in English. A few technical strings remain in English in both
languages: media playback helper/error text and child-process protocol messages, HEIC/AVIF hints,
certificate/trust and container refusal reasons, and some OOXML/PDF/shield/icon labels.

## Portable

To keep Quickloop on a USB stick or in a folder of its own, put an empty `settings.toml` next to
`quickloop.exe`. Quickloop then reads and writes that file and leaves `%APPDATA%` alone.

Previews still keep a small working folder in `%USERPROFILE%\AppData\LocalLow\quickloop`, logs go
to `%LOCALAPPDATA%\quickloop`, and nothing goes in the registry unless you tick **Start with Windows**.
