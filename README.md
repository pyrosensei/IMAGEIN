# IMAGEIN

**Resize and compress images for upload**

Right-click a photo and save a copy under 200 KB. That’s the workflow we’re designing for Windows. IMAGEIN works locally on one image at a time. It measures the encoded file, decodes it for inspection and verifies the saved bytes. The maximum is strict. **200 KB means fewer than 200,000 bytes.** A form can still have its own minimum, format, dimension and legibility rules.

## Where the project stands

- The [0.3 image engine](docs/ENGINE-0.3.md) and command-line evaluator have been tested on Windows x64. They handle still JPEG, PNG and WebP images. The evaluator example writes fresh files or reports an eligible original.
- `IMAGEIN.exe` is the renamed development build of the existing Win32 host. It still starts at 200 KB. The [new compact workflow](docs/FRONTEND.md), including a blank maximum, interactive crop and recoverable replacement in the window, is a design for review. The new workflow has no desktop acceptance results yet.
- The project was called Fits. The local checkout retains that folder name to keep prior evidence links valid. `dist` contains the archived 0.1 preview under the previous name. It is a different build. There is no published IMAGEIN release.

## Try the engine

Start in the project root with PowerShell 7. Use stable Rust for `x86_64-pc-windows-gnu` with rust-lld, LLVM-MinGW with `windres` and its C compiler on PATH. The tested workspace uses Rust 1.100.1. If this workspace has `local.ps1`, run `. .\local.ps1` to select its cached tools for the current shell. A clean checkout needs `cargo fetch --locked` before working offline.

```powershell
cargo test --release --locked --offline --lib --bin IMAGEIN
cargo build --release --locked --offline --bin IMAGEIN --examples
$evaluate = '.\target\release\examples\evaluate.exe'
& $evaluate .\pass-demo '.\docs\Field School.png' auto 200
Get-Content .\pass-demo\results.csv
```

Use a new output directory for every run. The [fictional student pass](docs/Field%20School.png) is a 333,672-byte PNG. At 200 KB the 0.3 evaluator produced a **129,917-byte PNG at 1,024 × 656**, with a reduced palette of 214 colors. Open the file in the report and check the small reference code `RS-2048-7K` at actual size. For a JPG-only form substitute `jpg` for `auto` and choose a new directory. The JPG result has different bytes.

The desktop development binary is `target\release\IMAGEIN.exe`. To open the current small window without installing a menu command, run `.\target\release\IMAGEIN.exe --quick '.\docs\Field School.png'`. Use disposable files for development checks. See [verification and release gates](docs/RELEASE.md) before distributing a build.

## What you control

- **Maximum file size** in decimal KB or MB, from 1 KB to 100 MB. IMAGEIN enforces an upper bound only. It never fills a file to an exact size. The current engine requires a maximum even for geometry edits.
- **Auto, JPG, PNG or WebP.** Auto can reuse a validated original or choose a different format. Choose an explicit format if the form requires one. PNG and WebP can retain transparency. A transparent selection requires explicit permission to flatten onto white for JPEG.
- **Detail and dimensions.** Automatic compression can reduce dimensions. `--keep` forbids this. Fixed JPG or WebP settings such as `--q=80` can require a smaller image. Q80 is a codec setting, with no guarantee about detail. `--lossless` requires identical upright pixels. A conflict or impossible target returns an error.
- **Geometry.** The engine accepts explicit upright crop coordinates, maximum bounds and exact pixel dimensions. Choose a matching crop or padding for an aspect mismatch. There is no automatic crop, enlargement or stretch. See [examples and limits](docs/ENGINE-0.3.md).

Inputs are limited to 64 MiB inclusive, 32 million pixels and 8,192 pixels per side. A verified larger output may fit the upload cap but be too large to reopen in IMAGEIN. Reuse retains metadata, including possible GPS. Fresh encodes may drop metadata or profiles and convert 16-bit data to 8-bit. No ICC color conversion is performed.

## Local operation and removal

No accounts, telemetry, automatic startup or resident listener. The app has an optional, per-user Explorer command for JPG, JPEG, PNG and WebP. Nothing installs on launch. Windows 11 may put **Resize with IMAGEIN…** in **Show more options**. If a legacy Fits command is detected, remove it with the old build before enabling IMAGEIN. Custom registrations are left alone.

If you explicitly enabled Explorer integration, use **File Explorer** in the desktop app to remove the command and its managed copy first. That copy lives under `%LOCALAPPDATA%\IMAGEIN\Explorer\<hash>\IMAGEIN.exe`. Close any open windows and delete the portable files. Keep your exported pictures and any recovery files. Uninstalling never requires changing a default image viewer.

[Credits and notices](CREDITS.md) · [Release checklist](docs/RELEASE.md) · [Frontend review](docs/FRONTEND.md) · [Historical 0.1 walkthrough](docs/DEMO.md)

IMAGEIN is open source under the [MIT License](LICENSE). [Contributions are welcome](CONTRIBUTING.md). This repository contains development source. No signed binary release has been issued.
