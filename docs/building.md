# Building from source

Quickloop builds as a Windows MSVC program. The platform-free part (the document layer and the
CLI) also builds and is tested on Linux, which is what the CI's Linux job covers.

## On GitHub

The workflow [.github/workflows/build.yml](../.github/workflows/build.yml) runs on every push to
`main`, every pull request and on demand:

- **linux** — `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test --workspace` (the platform-free document layer).
- **windows** — MSVC release build, `cargo test --workspace`, clippy and the portable zip
  (`quickloop-<ver>-win-x64.zip`, built from the tagged source and `pdfium.dll`), uploaded as a
  run artifact.
- **audit** — `cargo audit --deny warnings` over `Cargo.lock`.

Pushing a `vX.Y.Z` tag (matching `version` in `Cargo.toml`) attaches the zip, the unsigned
per-user `.msi` and `SHA256SUMS.txt` to a GitHub release, creating a draft if there is none yet.
Release binaries are not code-signed, so SmartScreen will warn on the exe and MSI. There is no
Microsoft Store or MSIX build.

## Portable zip and MSI locally

    cargo build --release --locked
    .\dist\release.ps1 -Out .\dist\release

writes `quickloop-<ver>-win-x64.zip`, `quickloop-<ver>-win-x64.msi` and `SHA256SUMS.txt`.
`dist\make-msi.ps1` builds the MSI alone with WiX 3.14.1 (`candle.exe`/`light.exe`, no .NET SDK):
on first use it downloads the pinned WiX binaries into `target\wix314`, checks their SHA-256,
and compiles `packaging\wix\quickloop.wxs` into a per-user install under `%LOCALAPPDATA%\Quickloop`
with a Start menu shortcut; it does not enable auto-start or touch other users' files.

## On Windows (MSVC)

Requirements: Rust (stable MSVC toolchain, `rustup default stable-msvc` or the pinned CI version),
Visual Studio Build Tools 2022 (or the Windows SDK `rc.exe` and linker on `PATH`; a Developer
Command Prompt has them).

    git clone <your Quickloop repo> && cd Quickloop
    cargo test --workspace
    cargo build --release

The release workflow builds the exe with `QUICKLOOP_REPO=<owner>/<repo>` (from
`github.repository`), so update checks, feedback and licence links point at that repository. A
local build without that variable uses `NArXPE/quickloop`; set it yourself for a fork whose
links should point elsewhere:

    $env:QUICKLOOP_REPO = "owner/repo"; cargo build --release --locked

The exe is `target\release\quickloop.exe`. The Windows build script embeds
`assets/quickloop.ico` and the version resource with `rc.exe`; if `rc` is not on `PATH`, run from a
"x64 Native Tools Command Prompt for VS 2022" or add the Windows SDK's `x64` bin folder to `PATH`.

To preview PDFs (and to run the Windows tests that open PDFs) put `pdfium.dll` next to the test
binaries and next to the release exe:

    # download build 8218 (chromium/8218) from bblanchon/pdfium-binaries
    curl.exe -fsSL -o pdfium-win-x64.tgz https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8218/pdfium-win-x64.tgz
    tar.exe -xzf pdfium-win-x64.tgz
    # verify against third_party/pdfium/SHA256SUMS (both the tgz and bin/pdfium.dll)
    copy bin\pdfium.dll target\debug\pdfium.dll
    copy bin\pdfium.dll target\debug\deps\pdfium.dll
    copy bin\pdfium.dll target\release\pdfium.dll

`third_party/pdfium/VERSION` names the build (`BUILD=8218` means release `chromium/8218`) and
`third_party/pdfium/SHA256SUMS` has the SHA-256 hashes of the tgz and of `bin/pdfium.dll`.
`pdfium.dll` is not committed; the workflow fetches and verifies it the same way.

## On Linux (document layer only)

    sudo apt install build-essential
    curl --proto '=https' -sSf https://sh.rustup.rs | sh -s -- -y
    . "$HOME/.cargo/env"
    cargo fmt --all -- --check
    cargo clippy --all-targets -- -D warnings
    cargo test --workspace

The Linux target runs the document-layer tests; the Windows window, Helper and pdfium-backed PDF
document are compiled and tested only on Windows.

## Measuring it yourself

    cd dist
    .\bench.ps1 -Files C:\some\file.pdf,C:\some\file.xlsx -Runs 5

This gives the median time to first pixel and the peak memory for each file, plus the idle
Helper's private bytes. Use real files, ideally from the network share your users open them from.
`dist\make-bench-test.ps1` generates a reproducible corpus when you have no sample files of your
own.

The full comparison against QuickLook and PowerToys Peek uses `dist/compare-quicklook.ps1`; see
[BENCHMARKS.md](../BENCHMARKS.md#how-it-was-measured) for the upstream qlite measurements and
[docs/dev/BASELINE.md](dev/BASELINE.md) for Quickloop's own baseline.
