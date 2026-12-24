# Using Quickloop with other file managers

Quickloop works in Explorer, on the desktop and in Open/Save dialogs with nothing to set up. This page
covers the other file managers it can work with, and how to set each one up.

All of this is **experimental**. Everything, File Pilot, One Commander and the QuickLook apps each stay off until you
turn them on in the settings file. Turning one on also turns on debug mode, so there's a log at
`%LOCALAPPDATA%\quickloop\quickloop-debug.log` if something misbehaves. The log lists the names of the
files you previewed, so check it before you share it. If something goes wrong, please
[open an issue](https://github.com/NArXPE/quickloop/issues) and say which file manager and
version you use.

## Changing the settings

Choose Settings in the tray menu and open the File managers tab, tick the ones you use and press
OK. Or edit the settings file by hand (`%APPDATA%\quickloop\settings.toml`, or the `settings.toml`
next to `quickloop.exe` if you run it portable), where the file managers live under `[apps]`:

```toml
[apps]
everything = false
filepilot = false
onecommander = false
quicklook_apps = false
space_to_app = false
```

The settings window applies a change at once. After editing the file by hand, choose **Exit** in
the tray menu and start Quickloop again.

| File manager | Setting | Space | Arrow keys and clicks follow | Uses the clipboard |
| --- | --- | --- | --- | --- |
| Explorer, desktop, Open/Save dialogs | none | yes | yes | no |
| Everything 1.5 (voidtools) | `everything = true` | yes | yes | no |
| Everything 1.4 (voidtools) | `everything = true` | yes | no | briefly |
| File Pilot | `filepilot = true` | yes | no | briefly |
| One Commander | `onecommander = true` | yes | no | briefly |
| RustyFiles, Arke | `quicklook_apps = true`, plus a setting in the app | yes | yes | no |
| Others with custom commands | a button or key you add | your key | no | no |

## Everything (voidtools)

1. Tick Everything under Settings > File managers (or set `everything = true` under `[apps]` and restart
   Quickloop).
2. In Everything's results, press Space to preview the selected file. Space in the search box
   types a space as usual.

In Everything 1.5, Quickloop reads the selected result straight from Everything's window, so nothing
touches your clipboard, and the arrow keys and clicks move the preview along, as in Explorer.

Everything 1.4 doesn't tell other programs which result is selected. There Quickloop asks Everything
to copy the selected path (its **Copy Full Name to Clipboard** command), reads it, and puts your
clipboard back, as QuickLook does. That happens on Space only, so the arrow keys and clicks don't
move the preview in 1.4.

**Run Everything normally, not as administrator.** Windows keeps programs that aren't elevated,
Quickloop included, from reading or sending keys to an elevated window, so Space does nothing there.
Quickloop shows a tray notice once when it sees Everything running as administrator. Everything only
needs admin rights to index your drives, and its Everything Service does that for it: tick
**Everything Service** under Tools > Options > General (or choose it when installing), then
untick **Run as administrator** if it's on, and start Everything again. The same goes for File
Pilot and One Commander: run them normally.

## File Pilot

1. Tick File Pilot under Settings > File managers (or set `filepilot = true` under `[apps]` and restart
   Quickloop).
2. In File Pilot's file list, press Space to open or close a preview.

File Pilot can't tell other programs which file is selected. So when you press Space, Quickloop
presses File Pilot's copy-path keys (Ctrl+Shift+C) for you, reads the path, and puts your
clipboard back as it was. Things to know:

- Keep Ctrl+Shift+C set to copy path in File Pilot, or Quickloop can't find the file.
- The path can still show up in clipboard history (Win+V) on some setups.
- The preview doesn't follow the arrow keys. Press Space again on the next file.
- File Pilot's own Space action (its side panel) is held back while Quickloop uses Space. See
  [Space in File Pilot and One Commander](#space-in-file-pilot-and-one-commander).

## One Commander

1. Tick One Commander under Settings > File managers (or set `onecommander = true` under `[apps]` and restart
   Quickloop).
2. In One Commander's file list, press Space to open or close a preview.

This works the same way as File Pilot: One Commander's copy-path keys are also Ctrl+Shift+C, and
the same notes apply. One Commander's own Space preview is held back while Quickloop uses Space.

## RustyFiles and Arke (apps that send files to QuickLook)

RustyFiles and Arke can hand the selected file to QuickLook themselves, over QuickLook's pipe.
With this switch on, Quickloop listens on that pipe in QuickLook's place, so they reach Quickloop
instead. The app reads its own selection, so Quickloop never touches the keyboard or the clipboard
there, and the preview follows the arrow keys and clicks.

1. Quit QuickLook if it runs (only one program can own the pipe), and keep it from starting
   with Windows.
2. Tick "RustyFiles, Arke" under Settings > File managers (or set `quicklook_apps = true` under
   `[apps]` and restart Quickloop).
3. Set up the app as below. Then press Space on a file to open the preview, and Space again to
   close it.

**RustyFiles:** turn on Settings > DirectLook > **Space opens QuickLook**. You can turn
DirectLook itself off on the same page.

**Arke:** open Settings > Integration > Programs and fill in two boxes. Replace the path with
where your `quickloop.exe` is.

- **Preview program for Space:**
  ```
  pipe:\\.\pipe\QuickLook.App.Pipe.{sid} QuickLook.App.PipeMessages.Toggle|{file} || "C:\Tools\quickloop\quickloop.exe" --toggle {file}
  ```
- **Message on selection change:**
  ```
  QuickLook.App.PipeMessages.Switch|{file}
  ```

The part after `||` is used when Quickloop isn't listening on the pipe (the switch is off, or Quickloop
isn't running): Arke then starts `quickloop.exe --toggle` itself, which works too but doesn't follow
the arrow keys. If you only want that, `"C:\Tools\quickloop\quickloop.exe" --toggle {file}` on its own
works as the preview program, with no switch in Quickloop.

## Space in File Pilot and One Commander

By default, when Quickloop opens or closes a preview in File Pilot or One Commander, the app doesn't
see that Space. Otherwise File Pilot's side panel or One Commander's own preview would open as
well. You have two ways to change that:

- **Let Space through as well:** set `space_to_app = true` under `[apps]`. Quickloop still opens its
  preview, and the app's own Space action runs too.
- **Give Quickloop its own key:** set `preview` under `[keys]`, for example `preview = "ctrl+q"` or
  `"f3"`. Space is then left to the app, and the key you chose opens and closes
  Quickloop's preview everywhere, including Explorer. Keys the preview already uses (P, F, F5,
  Ctrl+A, Ctrl+C, and Enter, which plays and pauses audio and video) can't be chosen.

## Directory Opus, Multi Commander, Total Commander and xplorer² (CLI fallback)

These four managers have no public selection hook Quickloop can use for Space (their scripting
APIs differ per version and often need a plugin). The supported route is the same CLI fallback,
bound to a key or toolbar button:

- **Directory Opus**: Settings > Customize > Keys (or Toolbars), create a new command of type
  *Standard Function (Opus or external)*: `"C:\Program Files\quickloop\quickloop.exe" --toggle "{filepath}"`,
  and bind it to Space or your key.
- **Multi Commander**: Configuration > Keyboard shortcuts, add a *User Defined Command* (external
  program): `quickloop.exe` with arguments `--toggle "{file}"`; for selection-following use a
  script that calls `--switch "{file}"` on focus change and `--close` on close.
- **Total Commander**: Configuration > Options > Misc > Redefine hotkeys, choose a key and the
  *User command*; in the usercmd.ini entry use `command=...\quickloop.exe` and `param=--toggle "%P%N"`
  (or `param=--switch "%P%N"` in a selection-following button).
- **xplorer²**: Customize > Keyboard, assign a user command running
  `quickloop.exe --toggle "$F"` (its selected-item placeholder); `--switch "$F"` follows the
  selection and `--close` closes the preview.

`--toggle`, `--switch` and `--close` never take focus from the manager and keep a debug log. If a
manager later offers a supported selection API, it can be added under `[apps]` as an opt-in.

## Other file managers (Total Commander, SpeedCommander, XYplorer, Directory Opus and others)

Many file managers can run a program on the selected file from a toolbar button or a key. Point
that command at Quickloop:

```
quickloop.exe --toggle "<the selected file>"
```

Write the full path to `quickloop.exe`, and use your file manager's placeholder for the selected
file in place of `<the selected file>` (check its help for the exact name). Then bind the command
to a key. The same key opens the preview and, pressed again on the same file, closes it. Pressed
on another file, it moves the preview to that file.

Previews opened this way always keep a debug log.

Two more commands help an app that wants the preview to follow its selection, when it can't use
QuickLook's pipe (for example because QuickLook is running and holds it):

```
quickloop.exe --switch "<file>"
quickloop.exe --close
```

`--switch` moves an open preview to another file, and `--close` closes it. Neither opens a
preview, so an app can run `--switch` every time its selection changes. Pinned previews are left
alone.

A launcher can also show the preview inside a frame of its own, with no title bar and in its
own colours, by adding `--host "<spec>"` to `--toggle` or `--switch`. The spec's keys (frame,
corners, theme, colours, and `ready` and `closed` events) are described at the top of
`src/host_frame.rs`. Without `--host`, nothing changes.
