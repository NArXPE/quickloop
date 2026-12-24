# Quickloop privacy policy

Quickloop collects no personal data. It has no telemetry, no crash reports, no ads and no accounts,
and it never sends your files, file names or anything about you anywhere.

## The network

Previews and the tray never use the network.

The copy from GitHub asks github.com for the newest release number when its settings window
opens. That is one plain request that sends nothing about you or your files (GitHub sees what
any web request shows, such as your IP address, under
[GitHub's own privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)).
If you choose to get beta or test builds, the request reads GitHub's releases feed instead.
If you press **Update now**, it downloads the release from github.com. You can switch the check
off on the settings window's About tab, or an administrator can switch it off for everyone.

## What Quickloop keeps on your computer

Everything Quickloop stores stays on your computer:

- its settings file (`%APPDATA%\quickloop\settings.toml`), with your choices and the last window
  position;
- logs in `%LOCALAPPDATA%\quickloop`: an error log if Quickloop crashes, and a debug log only if you
  turn debug mode on. These hold error messages, file names and timings, never file contents;
- copies of email attachments you preview, in `%USERPROFILE%\AppData\LocalLow\quickloop\tmp`,
  removed when the preview closes. Previews write only in that folder (LocalLow is the one
  Windows sets aside for sandboxed programs), so they can't change Quickloop's logs;
- a startup entry in the registry, only if you turn on **Start with Windows**;
- when installed with the optional per-user MSI, the program files live in
  `%LOCALAPPDATA%\Quickloop` and a Start menu shortcut in your own profile; uninstalling the MSI
  removes both and leaves your settings and logs for you to delete.

## Keys and clicks

To preview the file you selected, Quickloop watches for the Space key through a keyboard hook, and
for clicks through a mouse hook while a preview is open (so the preview follows your selection).
It acts on those keys and clicks only, and records or stores no keystrokes.

## Questions

Open an issue at https://github.com/NArXPE/quickloop/issues.

More detail on how Quickloop handles files it previews is in
[Security and privacy](docs/security-and-privacy.md).
