# Fits

**Development status** · The [0.3 backend](docs/ENGINE-0.3.md) can be built and tested separately. The following desktop walkthrough describes the existing 0.1 preview. Its download has not changed. The new controls and desktop release are pending a joint UI review.

Make a JPEG copy below an upload limit. Drop a picture, type the maximum in KB, inspect the result and save a new file. Runs locally on Windows x64.

**0.1.0 preview** · Working name · Unsigned · Owner and project license pending · No public release yet

![A fictional student pass reduced to 185,826 bytes, ready to save](docs/screens/dawn.png)

## Try the 200 KB example

1. Open `Fits.exe`. Drop [Field School.png](docs/Field%20School.png) on the window or press **Ctrl+O**. The fictional pass is 333,672 bytes.
2. Select **200** or type the form's maximum. Fits treats KB as 1,000 bytes. The copy must be **strictly smaller than 200,000 bytes**. You can enter 1–99,999 whole KB.
3. Select **Compare**. Click the reference number to zoom or select **100%**. Check that the small letters and numbers survived. Drag or use the arrow keys to pan with the limit field unfocused. **Fit** shows the entire frame. At 100% each output pixel gets one screen pixel. The original is aligned to the output dimensions for comparison.
4. Choose **Save a copy…** or **Ctrl+S** and pick a fresh JPG filename. This run produced [185,826 bytes](docs/Field-School-under-200KB.jpg) at 1024 × 656. Fits refuses existing paths, including the original. If the Windows dialog offers to replace a file, choose a new name.
5. Wait for **Saved and verified**. Fits reopens the new file, checks the exact bytes against the preview and decodes it. Choose **Copy file path**, then paste it into the file-name field of the form's Windows file picker.

![Synchronized 100 percent comparison of the lab number, time and reference](docs/screens/compare.png)

**The check covers a maximum only.** Fits never pads a file to an exact size. It does not enforce a minimum, a range, pixel requirements or face placement. Check the form separately. The [UPSC FAQ](https://upsconline.gov.in/OTRP/candidate/faq.php) illustrates how requirements can combine. No preset guarantees acceptance.

## What happens to the image

- One still JPEG or PNG at a time. At most 64 MiB, 32 megapixels and 8,192 pixels on either edge. Only the first of multiple dropped paths is opened.
- Fits applies the orientation reported by the decoder before processing. It never crops or upscales. It searches JPEG qualities 55–95, then reduces both dimensions proportionally if necessary, always using the original pixels. Review the new dimensions before saving.
- JPEG has no alpha. A transparent input is shown against white. **Use white background** explicitly enables that conversion. Open another image to decline. Keep the PNG if transparency is required.
- If even quality 55 at a 256-pixel long edge would exceed the limit, saving stays disabled. Smaller inputs retain their original long edge. This is a quality policy, not a guarantee of readability.
- A fresh lossy JPEG is made even for small inputs. It can be larger than the original. If the existing format and size already work, use the original. EXIF, location tags and embedded color profiles are not carried over. Wide-gamut colors may shift. Check fine details and any required metadata.
- No accounts, tracking, uploads, startup registration, tray or saved preferences. Only a deliberate path copy touches the clipboard. System clipboard history and cloud-synced folders are outside Fits. No image is written until you save. A failed disk write may leave an incomplete **new** file.

**Appearance** offers Light, Dark, Dawn and four accents. There is no idle animation. Use Tab and Shift+Tab to move focus, Enter or Space to activate buttons, and Ctrl+Q or the window close button to quit. Closing during a write may require another close after verification.

## Build the current backend

From the development checkout in PowerShell, use the configured GNU x64 Rust and LLVM-MinGW toolchain. On this PC run `. .\local.ps1` first. A new checkout needs the prerequisites in the [backend guide](docs/ENGINE-0.3.md#run-it). Use an unused name for the output folder.

~~~powershell
cargo test --release --locked --lib
cargo build --release --locked --lib --examples
.\target\release\examples\evaluate.exe .\pass-demo '.\docs\Field School.png' auto 200
~~~

The evaluator writes the verified copy and CSV reports to the requested folder. It installs no service or Explorer entry. To remove it, delete the example binary and any test copies you no longer need. The [0.3 measurement report](docs/ENGINE-0.3.md) covers limitations and the reproducible comparisons.

## Run, build and remove the archived 0.1 preview

The following commands apply to the 0.1 source archive. The current checkout is undergoing a backend upgrade.

Extract the portable Windows x64 ZIP and double-click `Fits.exe`. A working OpenGL graphics driver is required. No Rust installation is needed to run it. You can also pass one path, for example `.\Fits.exe "C:\Photos\campus.jpg"`.

For development use 64-bit Windows, stable Rust with Cargo and the native linker prerequisites for your target. The tested build used Rust 1.100.1, x86_64-pc-windows-gnu, Rust LLD and LLVM-MinGW 20261202 with its bin folder on the build shell's PATH. The GNU settings are in [.cargo/config.toml](.cargo/config.toml). A standard MSVC Rust setup with Visual Studio C++ Build Tools and Windows SDK should also work but is untested. Run from the folder containing Cargo.toml.

~~~powershell
cargo test --release --locked
cargo build --release --locked
.\target\release\fits.exe
~~~

The first build needs crates.io access. The source archive excludes the private toolchain, temporary trials and build cache. [Testing and measurements](docs/TESTING.md) describe the optional fixture scripts. Build again without the QA feature before packaging.

To remove the portable app, quit it and delete the extracted folder or executable. Keep any copies you saved elsewhere. Developers can also remove `target` and the optional private `.tools` and `.lab` directories. No system configuration needs reverting.

[Design studies](docs/DESIGN.md) · [Screens and demo](docs/DEMO.md) · [Credits](CREDITS.md) · [Release checklist](docs/RELEASE.md)
