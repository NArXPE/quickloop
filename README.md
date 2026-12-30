# Quickloop

**A small, fast file previewer for Windows.** Select a file in Explorer, press <kbd>Space</kbd>,
and see what's in it. Quickloop is a fork of [qlite](https://github.com/DavidMoffatt-web/qlite)
v0.3.1, inspired by [QuickLook](https://github.com/QL-Win/QuickLook), and is built to stay light
on shared hosts.

See [NOTICE.md](NOTICE.md) for the fork's credits and licence notices.

## Why Quickloop

qlite was written because of how QuickLook behaves on a shared Citrix host: every Office or PDF
preview went through the Windows preview handlers (prevhost.exe), at around 200 MB per user while
a preview is open. qlite keeps one small process per user in the background, at a few MB, which
only listens for the preview key; each preview runs in its own process and draws the file itself.
Quickloop keeps that design and continues from qlite v0.3.1.

Built with AI assistance, reviewed and tested by its contributors.

## Highlights

- **Fast.** Upstream qlite measured a median of 39 ms from key press to finished preview in
  [its benchmark](BENCHMARKS.md); Quickloop's own baseline is in
  [docs/dev/BASELINE.md](docs/dev/BASELINE.md).
- **Light.** A few MB in the background and about 10 MB median while previewing. No GPU needed.
- **No Office required.** Word, Excel, PowerPoint, Outlook and PDF files are drawn by Quickloop
  itself.
- **Careful with files.** Previews run in a sandbox, never go online and never change or delete
  your files. See [Security and privacy](docs/security-and-privacy.md).
- **Works where you are.** Explorer, the desktop, Open/Save dialogs, and (experimental) other
  [file managers](docs/file-managers.md).
- **Ready for shared hosts.** One read-only copy for everyone, settings an administrator can lock,
  and updates without signing users out. See [Installing on a shared host](docs/shared-host.md).

## Benchmark

The upstream qlite benchmark (2026-12-15, 174 files) is kept in [BENCHMARKS.md](BENCHMARKS.md) as
a reference for the codebase Quickloop starts from:

| | qlite 0.3.0 | QuickLook 4.5 | PowerToys Peek 0.102 |
|---|---:|---:|---:|
| Files with a real preview (of 174) | **160** | 154 | 136 |
| Key press to finished preview (median) | **39 ms** | 336 ms | 221 ms |
| Peak RAM while previewing (median) | **10 MB** | 537 MB | 1.74 GB |
| Resident after all the previews | **3.5 MB** | 283 MB | 2.82 GB |

Quickloop's own baseline for this machine (idle memory, peak preview memory, key-to-preview
latency, executable and zip size) is recorded in [docs/dev/BASELINE.md](docs/dev/BASELINE.md) and
repeated at every phase gate.

## What it previews

| Kind | Formats |
|---|---|
| Documents | PDF, Word (docx, doc, rtf, odt), PowerPoint (pptx, ppt), OpenDocument slides (odp), e-books (epub), Jupyter notebooks (ipynb) |
| Spreadsheets and data | xlsx, xls, xlsb, ods, csv, SQLite databases (sqlite, db: the tables and their first rows) |
| Email | Outlook msg, eml |
| Pictures | jpg, png, gif, bmp, HEIC, AVIF, WebP, multi-page TIFF, icons, WMF/EMF, JPEG XR, SVG (and gzipped .svgz), Illustrator (ai), EPS (the preview saved in it), Photoshop (psd, psb), camera RAW (cr2, cr3, nef, arw, dng, raf, rw2 and more) |
| Audio and video | mp3, m4a, wav, flac, wma, ogg, opus, aiff, mp4, mov, mkv, wmv, avi, webm, mpg, ts, flv and more, using the decoders Windows already has, on the CPU |
| Text and code | plain text, Markdown (also MDX, AsciiDoc, reStructuredText, with a heading outline on Ctrl+Shift+L), JSON, XML, source code coloured in about 25 languages including roff/man and `.http` requests, and any file that starts like text (README, Makefile, .bashrc) |
| Web pages and help | HTML, MHTML, CHM (title and any uncompressed text), `.url`, `.svgz` (gzip SVG) rendered natively without scripts or network |
| Archives | the files inside zip, 7z, rar, tar, gz, xz, bz2, disc images (iso), and zip-based packages (jar, aab, nupkg, vsix, whl, msix), as a folder tree; click a file (in anything but rar) to preview it there, or Ctrl/Shift+click files and folders and copy them out with Copy to… |
| Other | fonts (ttf, otf, ttc, woff, woff2), programs and installers (exe, dll, msi: version, maker and signer, never run), certificates (cer, crt, pem, p7b, pfx), torrents (name, size, info hash, trackers and files), calendar and contact files, folders |
| Forensics and packages | ELF and Mach-O headers, Windows Prefetch, crash dumps, shell links (.lnk), WinMD, managed resources, hex view of raw binaries; asar, apk, OLE compound files, dmg, deb, rpm, ipa, hap, wgt, AppImage and Visio cards |
| 3D models | OBJ, STL, PLY and glTF/GLB, flat-shaded on the CPU with a ground grid (drag or click to rotate; zoom and pan as a picture) |

Anything else gets a card with the file's name, type, size and date. Office documents won't look
exactly as they do in Office: text, formatting, tables and pictures come through, while charts and
embedded objects show as a labelled box.

## Get started

Quickloop is distributed as a portable zip on GitHub Releases (no Microsoft Store or MSIX build):

1. Download `quickloop-<version>-win-x64.zip` and `SHA256SUMS.txt` from Releases (or the optional
   unsigned per-user `quickloop-<version>-win-x64.msi`).
2. Right-click the zip, choose **Properties**, tick **Unblock** and press OK.
3. Unzip it to a folder of your own, for example `%LOCALAPPDATA%\quickloop`. Keep `pdfium.dll` next
   to `quickloop.exe`. Or run the MSI: it installs per user into `%LOCALAPPDATA%\Quickloop` with a
   Start menu shortcut and an uninstaller in Settings > Apps.
4. Run `quickloop.exe`. It goes to the tray. Choose **Start with Windows** there to keep it running.

Quickloop runs on 64-bit Windows and needs no installer. Release zips are built from the tagged
source by [the build workflow](.github/workflows/build.yml) on GitHub's runners. The exe is not
code-signed, so see the [FAQ](#faq) if Windows warns you.

Installing for many users on Citrix or RDS? Follow [Installing on a shared host](docs/shared-host.md).

## Shortcuts

| Key | Action |
|---|---|
| <kbd>Space</kbd> | Open the preview, or close it (the key can be changed in Settings) |
| <kbd>Esc</kbd> | Close the preview, even a pinned one |
| <kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd> or a click | Move to another file in Explorer; the preview follows |
| <kbd>P</kbd> | Pin the preview, so it stays open while you look at other files |
| <kbd>F</kbd> | Switch between fill and fit |
| <kbd>F11</kbd> | Fullscreen on the current monitor |
| <kbd>Ctrl</kbd>+<kbd>Wheel</kbd> | Zoom; drag to pan when zoomed |
| <kbd>Ctrl</kbd>+<kbd>0</kbd> | Reset zoom to 100% |
| <kbd>Alt</kbd>+<kbd>Z</kbd> / <kbd>Alt</kbd>+<kbd>L</kbd> | Word wrap / line numbers in text previews |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | Show or hide the Markdown heading outline (click a heading to jump; lists the headings that fit in the window) |
| <kbd>T</kbd> | Page thumbnails in PDFs, slides and multi-page TIFFs |
| <kbd>Ctrl</kbd>+<kbd>A</kbd>, <kbd>Ctrl</kbd>+<kbd>C</kbd> | Select and copy text |
| <kbd>Enter</kbd> | Play or pause audio and video |
| <kbd>F5</kbd> | Reload the file |

## Documentation

- [Settings](docs/settings.md): the settings window and file, preview key, theme, portable mode
- [Installing on a shared host](docs/shared-host.md): Program Files copy, settings for everyone, admin updates and rollback
- [Other file managers](docs/file-managers.md): Everything, File Pilot, One Commander, RustyFiles, Arke and others
- [Security and privacy](docs/security-and-privacy.md): the sandbox, memory limits, the update check
- [Privacy policy](PRIVACY.md): what Quickloop stores and sends (nothing about you)
- [Building from source](docs/building.md): on Windows MSVC or Linux, and measuring it yourself
- [Baseline](docs/dev/BASELINE.md): Quickloop's measured idle memory, preview memory, latency and size
- [Benchmarks](BENCHMARKS.md): upstream qlite vs QuickLook and PowerToys Peek, in full

## FAQ

**Windows says "Windows protected your PC".**
Quickloop isn't code-signed. Click **More info**, then **Run anyway**. Unblocking the zip before you
unzip it (step 2 above) usually avoids the warning. On a managed PC, AppLocker or similar rules may
block unsigned programs; your IT team can allow `quickloop.exe` by its path or file hash. Or
[build it yourself](docs/building.md).

**Do I need Office installed?**
No. Quickloop reads Office, Outlook and PDF files itself.

**Does it go online?**
Only when the settings window opens, to ask github.com for the newest version number. Previews and
the tray never do. You can turn that check off. See [Security and privacy](docs/security-and-privacy.md).

**Can I run it alongside QuickLook or qlite?**
Yes, but both will open a preview when you press Space. Change Quickloop's preview key in Settings
(Ctrl+Space or F3, for example) to keep both.

**Can I keep it on a USB stick?**
Yes. Put an empty `settings.toml` next to `quickloop.exe` and Quickloop keeps its settings there. See
[Settings](docs/settings.md#portable).

**How do I update it?**
Settings > About shows when a new version is out and offers **Update now**. On a shared host the
administrator updates the shared copy with `--admin-update`.

**How do I uninstall it?**
Untick **Start with Windows** in the tray, choose **Exit**, and delete the folder you unzipped it
to. Your settings are in `%APPDATA%\quickloop`, logs in `%LOCALAPPDATA%\quickloop` and a small working folder
in `%USERPROFILE%\AppData\LocalLow\quickloop`; delete those too if you like.

## License

GPL-3.0-or-later, see `LICENSE`. `NOTICE.md` records the modifications and credits, and
`THIRD-PARTY-NOTICES.txt` lists the licenses of the Rust crates and the libraries bundled in
`pdfium.dll`.
