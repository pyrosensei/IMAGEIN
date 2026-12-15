# IMAGEIN

**Resize and compress images for upload**

**[Download the Windows x64 preview](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.2/IMAGEIN-0.3.2-windows-x64.zip)** · [0.3.2 release notes and checksums](https://github.com/pyrosensei/IMAGEIN/releases/tag/v0.3.2) · [Build and packaging guide](tools/PACKAGING.md)

Extract the ZIP and open **IMAGEIN.exe**. This preview is unsigned. Windows may show a warning. First launch starts a tray icon and enables **Start with Windows**. You can uncheck that option in the tray menu. For an offline session without startup changes, run `IMAGEIN.exe --offline --portable`.

For right-click access, choose **File Explorer** in the full editor and add the classic command. On Windows 11 look under **Show more options**. The first-level Windows 11 menu shown on the development PC requires a separately registered package.

Drop in a picture, choose a limit such as **35 KB** and inspect the result before saving a copy. IMAGEIN measures the encoded file, decodes the result and verifies the saved bytes. Pictures are processed on your PC. The desktop preview checks GitHub for new releases. A limit of 35 KB means **fewer than 35,000 bytes**. Check any separate minimum, format and dimension rules on your form.

## Updates and privacy

The standalone preview checks the [public GitHub releases](https://github.com/pyrosensei/IMAGEIN/releases) in the background when the full editor starts, at most once every 24 hours. This includes ordinary `--portable` launches. The tray, sign-in and right-click launches do not make an automatic request. Compact shows a cached newer version or **Check for updates…**. Open that panel to check manually. A newer version offers **View release on GitHub**. You decide whether to download it. IMAGEIN never downloads an update, runs an installer or replaces itself.

Use **Updates → Check automatically once a day** to turn off automatic requests. This persists across launches. An explicit **Check for updates** can still contact GitHub. To start with all release network actions disabled, run `IMAGEIN.exe --offline --portable`. Put `--offline` first. Opening the app offline does not change the saved preference.

The HTTPS request sends a fixed application name to api.github.com. GitHub sees the connection IP. IMAGEIN sends no images, file paths, account identifiers or usage analytics. The app stores the last attempt time, update preference and latest eligible version locally under `%LOCALAPPDATA%\IMAGEIN\Updates`. Removing this directory resets automatic checks to on. The [release notes for contributors](docs/RELEASE.md) explain the preview channel and Store build.

## Use the Windows desktop app

The default editor opens with **Maximum size** blank. Opening a photo alone makes no export. Choose one or combine several edits.

1. Enter KB or MB, or click a preset. The presets always use decimal KB. With a blank maximum you can crop, resize or convert without a file-size target.
2. Pick **Auto**, **JPG**, **PNG** or **WebP**. Try Auto quality first. If a fixed Q costs too many pixels, **Try Auto quality** keeps the format and other edits. PNG can reduce colors. Allow smaller PNG dimensions explicitly if a cap still cannot be reached. A very small limit can require a thumbnail. Check the final dimensions before saving.
3. Use **Fit & options** for proportional upper bounds. Use **Crop & exact size** for an interactive upright crop or a fixed canvas. Drag an edge, or type source coordinates. Choose **Match ratio** deliberately to trim the selection, or use white, transparent or custom RGB padding. Apply changes to the preview.
4. In Compact choose **Inspect** to compare. **100%** shows output pixels and **Source 1:1** shows the original. Drag to pan. Check text, faces and signatures.
5. Choose **Save beside original** or **Save elsewhere**. After saving, use **Copy path** to paste into a file picker. An eligible original can be used without writing another file. Editor saves require a ready result. Editing clears the previous proof. The desktop does not offer replacement.

**Appearance** — Choose **Inspect → Appearance** from Compact or **Appearance** in the full editor. Light, Dark, Dawn and the accent are saved immediately for this Windows user. New windows, including Explorer launches and `--portable` sessions, read the same choices. Already open windows keep their current appearance. Dawn uses a gradient in the full window and a light background in Compact. Closing another editor cannot undo a newer choice.

**Startup behavior** — A normal standalone launch also starts the tray and defaults **Start with Windows** on once for the current Windows user. At sign-in only the tray opens. Click or right-click the IMAGEIN check mark in the notification area, possibly under the hidden-icons arrow. Use **Open IMAGEIN**, **Open image…**, **Start with Windows** or **Exit tray**. Closing an editor releases that window and its image data. Exit tray leaves existing editors and the sign-in preference alone. Unchecking the setting persists across launches. Launch with **`--portable`** to skip the tray and startup settings.

**Explorer** — The optional classic command is under **File Explorer** in the full editor. Once enabled, right-click a photo and choose **Resize with IMAGEIN…**. On Windows 11 check **Show more options**. The [first-menu extension](explorer/README.md) and [unsigned package staging](modern/README.md) are separate from the standalone executable. The portable executable alone cannot put the command in the first Windows 11 menu. The separately installed 0.3.1 extension was verified locally for PNG and WebP. Both current shell commands open only the compact editor. They bypass the tray and startup settings. If the old classic command is installed, use Add classic command to update the managed copy, or remove it before switching to a modern installation. No signed installer is available.

## Where the project stands

Version 0.3.2 targets Windows x64. The project was previously called Fits. The local checkout keeps that folder name for historical links, and the archived 0.1 preview in `dist` is a different build. See [desktop checks](docs/DESKTOP.md) and the [0.3 engine checkpoint](docs/ENGINE-0.3.md). The [original design study](docs/FRONTEND.md) includes ideas beyond this build.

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

For a dimensions-only evaluator run, replace the numeric limit with `none` and add a constraint such as `--width=720`.

The desktop development binary is `target\release\IMAGEIN.exe`. To open the current small window without installing a menu command, run `.\target\release\IMAGEIN.exe --portable --quick '.\docs\Field School.png'`. Use disposable files for development checks. See [verification and release gates](docs/RELEASE.md) before distributing a build.

## What you control

- **Maximum file size** in decimal KB or MB, from 1 KB to 100 MB. IMAGEIN enforces an upper bound only. It never fills a file to an exact size. A blank maximum in the editor or `none` in the evaluator makes the target optional. The independent output resource guard is 128 MiB.
- **Auto, JPG, PNG or WebP.** Auto can reuse a validated original or choose a different format. Choose an explicit format if the form requires one. PNG and WebP can retain transparency. A transparent selection requires explicit permission to flatten onto white for JPEG.
- **Detail and dimensions.** Automatic compression can reduce dimensions. `--keep` forbids this. Fixed JPG or WebP settings such as `--q=80` can require a smaller image. Q80 is a codec setting, with no guarantee about detail. `--lossless` requires identical upright pixels. A conflict or impossible target returns an error.
- **Geometry.** The engine accepts explicit upright crop coordinates, maximum bounds and exact pixel dimensions. Choose a matching crop or padding for an aspect mismatch. There is no automatic crop, enlargement or stretch. See [examples and limits](docs/ENGINE-0.3.md).

Inputs are limited to 64 MiB inclusive, 32 million pixels and 8,192 pixels per side. A verified larger output may fit the upload cap but be too large to reopen in IMAGEIN. Reuse retains metadata, including possible GPS. Fresh encodes may drop metadata or profiles and convert 16-bit data to 8-bit. No ICC color conversion is performed.

## Local operation and removal

No accounts or telemetry. The first normal run uses the executable’s current absolute path for the current user’s **IMAGEIN** Run value. Choose a stable folder before launching. Turn **Start with Windows** off from the tray before moving or deleting that file, then choose **Exit tray**. The preference marker `StartupInitialized` under `HKCU\Software\IMAGEIN` prevents future automatic re-enabling. A conflicting Run entry is left alone. Windows policies or manual startup changes can prevent sign-in launch.

After closing all editors, remove `%LOCALAPPDATA%\IMAGEIN\Appearance` to reset the two appearance choices. This leaves the startup preference alone. If you explicitly enabled classic Explorer integration, use **File Explorer** in the desktop app to remove the command and its managed copy first. That copy lives under `%LOCALAPPDATA%\IMAGEIN\Explorer\<hash>\IMAGEIN.exe`. Close any open windows and delete the portable files. Keep your exported pictures and any recovery files. Uninstalling never requires changing a default image viewer.

[Credits and notices](CREDITS.md) · [Release checklist](docs/RELEASE.md) · [Frontend review](docs/FRONTEND.md) · [Historical 0.1 walkthrough](docs/DEMO.md)

IMAGEIN is open source under the [MIT License](LICENSE). [Contributions are welcome](CONTRIBUTING.md). This repository contains development source. No signed binary release has been issued.
