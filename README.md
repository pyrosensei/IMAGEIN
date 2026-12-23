<div align="center">

<img src="docs/media/imagein.png" width="76" alt="">

# IMAGEIN

**Fit an image under your upload limit. Check the details before you save.**

[**Download EXE ↓**](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/IMAGEIN.exe) &nbsp; · &nbsp; [**Download ZIP ↓**](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/IMAGEIN-0.3.3-windows-x64.zip) &nbsp; · &nbsp; [IMAGEIN 0.3.3 release](https://github.com/pyrosensei/IMAGEIN/releases/tag/v0.3.3)

<sub>Windows x64 &nbsp; / &nbsp; Rust &nbsp; / &nbsp; MIT</sub>

[Watch&nbsp;demo](#demo) &nbsp; · &nbsp; [Architecture](#architecture) &nbsp; · &nbsp; [Build from source](#build-from-source)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/media/editor-dark.png">
  <img src="docs/media/editor-dawn.png" width="100%" alt="IMAGEIN previews a 34,144-byte WebP of a fictional student pass under a 35 KB limit. The original PNG and the copy are both 1,024 by 656 pixels.">
</picture>

<p align="center">
  <a href="docs/Field%20School.png">Original PNG</a> &nbsp; 333,672 bytes &nbsp; → &nbsp; <a href="docs/media/field-school-35kb.webp">Saved WebP</a> &nbsp; 34,144 bytes<br>
  <sub>Same 1,024 × 656 dimensions. About 90% fewer bytes. The sample file was saved in 0.3.2. The redesigned editor shows the same result.</sub>
</p>

## Your form says “under 35 KB”

Drop in a photo, scanned signature or screenshot. Enter **35** in **Maximum size** and leave **Auto** selected unless the form specifies a format. IMAGEIN tries different encodings on your PC and shows you the result before you save.

1. **Check the numbers.** The file must be smaller than 35,000 bytes. Exactly 35,000 fails. The form may also require a minimum size, particular dimensions or a specific file type.
2. **Check the detail.** Choose **Compare → 100%** and drag to pan. In the [sample pass](docs/Field%20School.png), see if you can still read `RS-2048-7K` above the barcode. From the compact window, choose **Inspect** first.
3. **Save beside original** or **Save elsewhere**. Wait for **Saved and verified**, then **Copy path** and paste it into the form’s file picker. If you see **Already fits**, you can use the original without writing a file.

IMAGEIN checks the file and the constraints you entered. Only the receiving site can confirm acceptance.

<details>
<summary><strong>See Compact and compare the small print at 100%</strong></summary>

<p align="center">
  <img src="docs/media/compact.png" width="420" alt="Compact shows all four formats, the byte limit and the measured output above Save beside original.">
</p>

Choose **Inspect → Compare → 100%**. Look at the thin lines in the barcode and the reference number. Drag the image to move both views together.

![Original on the left and the 35 KB WebP on the right, aligned at actual size in IMAGEIN.](docs/media/compare.png)

</details>

## Get started

Choose one download for **Windows x64**. Both contain the same unsigned executable. Windows may show a publisher warning. [Check the SHA-256 hashes](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/SHA256SUMS.txt) before opening it.

- **[IMAGEIN.exe](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/IMAGEIN.exe)** — Save the standalone app in a folder you plan to keep and double-click it. No installation required.
- **[Windows ZIP](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/IMAGEIN-0.3.3-windows-x64.zip)** — Extract the folder and open `IMAGEIN.exe`. This includes setup instructions, the [MIT license](LICENSE) and [third-party notices](THIRD-PARTY.txt). Keep the license and notices with the app when redistributing it.

The [0.3.3 release](https://github.com/pyrosensei/IMAGEIN/releases/tag/v0.3.3) checks for **stable releases only**. The older 0.3.2 executable also checks for previews. [Download the 0.3.3 source ZIP](https://github.com/pyrosensei/IMAGEIN/releases/download/v0.3.3/IMAGEIN-0.3.3-source.zip) to build it yourself.

> [!IMPORTANT]
> The first normal launch starts a tray icon and enables **Start with Windows** for your account. Uncheck it from the tray menu to opt out. Only the tray opens at sign-in. The full editor checks GitHub for updates at most once a day. **Images stay on your PC.**

| How you want to work | What to do |
| --- | --- |
| Open the full editor | Double-click `IMAGEIN.exe` and drop in one still JPG, PNG or WebP. |
| Skip the tray and startup changes | Run `.\IMAGEIN.exe --portable` in PowerShell. |
| Skip update requests too | Run `.\IMAGEIN.exe --offline --portable`. Keep `--offline` first. |
| Start from a file | In the full editor, choose **File Explorer** and add the classic command. Right-click a supported file → **Show more options → Resize with IMAGEIN…** on Windows 11. |
| Try Compact without installing a command | Run `.\IMAGEIN.exe --offline --portable --quick ".\photo.jpg"` with your own path. |

Both downloads offer the classic command. The first-level Windows 11 command requires a [separately registered package](modern/README.md). Both commands open the compact editor and skip startup changes. There is no public Microsoft Store package for this release.

## Choose what matters

| The requirement | Start here | What to inspect |
| --- | --- | --- |
| A strict KB or MB maximum | Type a custom value or use **50 / 100 / 200 / 500 KB**. | Presets always use decimal KB. A maximum sets an upper bound only. |
| Keep the original pixel dimensions | **Fit & options → Keep original dimensions** | A small limit may be impossible at that resolution. |
| Fit inside a rectangle | Set maximum width or height in **Fit & options**. | The image keeps its proportions. A byte limit can make it smaller still. |
| Exactly 600 × 600 pixels | **Crop & exact size** → set both dimensions. | Drag the crop, use **Match ratio** to trim around its center, or add white, clear or custom RGB padding. |
| Resize, crop or convert only | Leave **Maximum size** blank and make the edit. | No byte target applies. Opening a file alone creates no export. |
| Keep a transparent signature | Use PNG or WebP. | JPG requires your permission to flatten transparent pixels onto white. |

<details>
<summary><strong>Why can a higher quality setting make the image harder to read?</strong></summary>

At a fixed byte limit, a higher JPG or WebP setting can leave room for fewer pixels. Q90 is an encoder setting. It does not mean 90% of the original detail survives.

In a [desktop test](docs/DESKTOP.md#tested-in-the-actual-editor) with one 198,474-byte portrait, these were the measured JPG results.

| 35 KB maximum | Output | Dimensions |
| --- | ---: | ---: |
| Auto quality | 34,680 bytes | 487 × 1,028 |
| Q90 | 34,756 bytes | 239 × 504 |

Auto kept over four times as many pixels on this image. **Try Auto quality** keeps your format, crop and limit. Inspect the new result before saving.

</details>

<details>
<summary><strong>Why did PNG refuse 50 KB? What happens at 2 KB?</strong></summary>

PNG stores the pixels it receives losslessly. Reducing the palette first changes the colors. Reducing dimensions discards detail. These are separate decisions.

On the same portrait, the 50 KB PNG attempt stopped at the original dimensions. Choosing **Allow smaller PNG dimensions** produced a 47,775-byte PNG at 272 × 574 with 64 colors. If you need the original dimensions, raise the limit or try WebP when the form allows it.

The ordinary search usually stops at a 256 px long edge. If offered, **Thumbnail** lets you try smaller bounds explicitly. At 2 KB this portrait reached 1,990 bytes as a 95 × 200 JPG. Check whether a copy that small is useful. The button prepares another preview and leaves saving to you.

</details>

<details>
<summary><strong>Keyboard controls and appearance</strong></summary>

| In the main editor | Shortcut |
| --- | --- |
| Open an image / focus the maximum | <kbd>Ctrl</kbd> + <kbd>O</kbd> / <kbd>Ctrl</kbd> + <kbd>L</kbd> |
| Fit the preview / inspect at 100% | <kbd>Ctrl</kbd> + <kbd>0</kbd> / <kbd>Ctrl</kbd> + <kbd>1</kbd> |
| Move between presets or formats, then apply | Left / Right, then Enter or Space |
| Pan at actual size with the preview active | Arrow keys |
| Save a ready result / choose another location | <kbd>Ctrl</kbd> + <kbd>S</kbd> / <kbd>Ctrl</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> |
| Close this editor | <kbd>Ctrl</kbd> + <kbd>Q</kbd> |

[**Appearance**](docs/media/appearance.png) offers Light, Dark and Dawn with Iris, Jade, Berry or Clay accents. Choose **Inspect → Appearance** from Compact. Dawn uses a gradient in the full editor and a light surface in Compact. Each choice is saved immediately for this Windows user. Future windows share it, including portable and Explorer sessions. Existing windows keep their current appearance.

</details>

## Architecture

The Rust library prepares a **proof** for the desktop editor. It ties one source and one set of choices to the encoded bytes, a digest of the decoded pixels and the measured file size. Changing a setting invalidates the proof. Saving writes those same bytes without encoding the picture again.

![The 35 KB example flows from source validation through encoding and human inspection to a verified save. Editing returns to the worker.](docs/media/pipeline.svg)

| Layer | Responsibility | Source |
| --- | --- | --- |
| Windows host | Parse launch modes, route keyboard and pointer input, paint native controls at the current DPI. | [main](src/desktop/main.rs) · [native](src/desktop/native.rs) · [view](src/desktop/view.rs) · [paint](src/desktop/paint.rs) · [dialogs](src/desktop/dialogs.rs) |
| Editor and worker | Map a crop to upright pixels, cancel stale requests and load detail on demand. | [editor](src/desktop/editor.rs) · [selection](src/desktop/editor/selection.rs) · [jobs](src/jobs.rs) · [preview](src/preview.rs) |
| Input | Recognize the container, validate dimensions and metadata, decode and apply orientation. | [input](src/input.rs) · [JPEG validation](src/jpeg/validate.rs) · [pixels](src/pixels.rs) |
| Processing | Plan bounds, select an encoder, measure trials and assess detail. | [limits](src/limits.rs) · [geometry](src/geometry.rs) · [search](src/search.rs) · [codecs](src/codecs.rs) · [scoring](src/score.rs) |
| Output | Check format, dimensions, transparency and size, then verify the file on disk. | [proof](src/lib.rs) · [storage](src/store.rs) |
| Windows integration | Handle appearance, sign-in, the notification area, Explorer and release notices separately. | [appearance](src/desktop/appearance.rs) · [tray](src/desktop/tray.rs) · [classic verb](src/integration.rs) · [modern DLL](explorer/src/lib.rs) · [updates](src/desktop/updates.rs) |

<details>
<summary><strong>01 &nbsp; A responsive window with a bounded preview</strong></summary>

Each editor has one active image job, one pending request and one answer slot. Typing clears the previous proof immediately. A short delay groups edits before expensive work starts. Newer requests supersede stale ones, and the worker exits after draining the queue.

A [thumbnail](src/thumbnail.rs) can use Windows Imaging Component for JPEG, scaled WebP decoding or a full decode. The preview keeps a small image with a maximum edge of 384 pixels. At 100%, the worker can decode the full input again, retaining up to 2.4 million visible detail pixels across both views. The two sides are decoded separately. This reduces idle memory at the cost of extra work when panning.

In [tests of the redesigned editor](docs/DESKTOP.md#timing-on-this-pc), an empty Inspect window used 28 MiB of working memory. Editing the sample pass and zooming peaked at 36 MiB. A separate format test peaked at 50.2 MiB. An [earlier tray test](docs/DESKTOP.md#measurements) measured 11.7 MiB. Larger pictures can need substantially more memory.

</details>

<details>
<summary><strong>02 &nbsp; Input checks, orientation and geometry</strong></summary>

- The engine checks JPEG scan data, PNG chunk boundaries and CRCs, and WebP RIFF lengths and padding. It rejects animated input and conflicting orientation metadata. A thumbnail alone cannot authorize reuse or saving.
- The crop editor maps the displayed image rectangle back to upright source coordinates. The resize filter sees only the selected pixels, so neighboring content cannot bleed in from outside the crop. The engine uses alpha-aware Lanczos3 resizing.
- A fixed canvas needs a matching selection or explicit padding. The app never silently stretches a face or chooses a crop. Transparency is checked in the selection before resampling. Transparent padding also counts.
- The input guards are **64 MiB**, **32 million pixels** and **8,192 pixels per side**. The user maximum ranges from 1 KB to 100 MB. An independent **128 MiB** encoded-output guard also applies without a target. An output larger than 64 MiB can be valid yet too large for IMAGEIN to reopen.

See [input tests](src/input/tests.rs), [progressive JPEG cases](src/jpeg/tests_progression.rs) and [geometry tests](src/geometry/tests.rs).

</details>

<details>
<summary><strong>03 &nbsp; How Auto spends a byte budget</strong></summary>

1. **Reuse first.** If the validated source already meets the request, IMAGEIN can return the original path. A compatible JPEG close to the limit may also benefit from [repacking](src/jpeg.rs) without changing decoded pixels.
2. **Respect the selected edit.** With no byte target, Auto normally keeps the source format where compatible. A fresh conversion uses the requested geometry without another round of shrinking to save bytes. Invalid text blocks the job.
3. **Choose trials.** For capped requests, the engine samples flat areas, strong edges and, on larger images, tiles at native resolution. This helps distinguish text and artwork from photographs. Estimates guide the next trial. Only the complete encoded length can pass.
4. **Check the trade-off.** Some palette candidates are decoded and scored for color error and thin strokes before the engine chooses between alternatives. The search is bounded. Failure means no candidate passed the current search and constraints.

| Path | Implementation |
| --- | --- |
| JPEG | `mozjpeg-rs` with optimized Huffman coding. Full chroma helps colored text. Many photo trials use 4:2:0 and skip memory-intensive DC trellis optimization. |
| PNG | Full-color encoding, exact indexed palettes for suitable artwork, or reduced colors through `quantette`. Explicit PNG resizing requires permission when a cap alone would force smaller dimensions. |
| WebP | `libwebp` provides lossy, near-lossless and lossless paths. Alpha is checked against the expected result after geometry changes. |

The [quality comparisons](docs/benchmarks/backend-0.3.csv) and [process measurements](docs/benchmarks/backend-0.3-cost.csv) are historical benchmark data. The desktop uses cheaper estimates during a real edit.

</details>

<details>
<summary><strong>04 &nbsp; What “Saved and verified” means</strong></summary>

The engine decodes a fresh output, checks its format, actual byte length, dimensions and expected alpha, and records a digest of the pixels. Claims of pixel preservation require equality with the source.

Before writing, the worker checks the source identity and the current recipe. It stages the result in the destination directory, compares the locked file with the proof in 64 KiB chunks through end of file, and checks the decoded format and pixel digest. It commits to an unused name and verifies again. A name collision beside the original gets a numbered alternative. An explicit destination that already exists requires another name.

The desktop offers new files and original reuse. Recoverable replacement exists only in the library and requires separate consent for that exact source and proof. [Storage tests](src/store.rs) cover interrupted writes, conflicts and rollback.

</details>

<details>
<summary><strong>05 &nbsp; The Windows shell, tray and release channels</strong></summary>

The classic Explorer command uses a managed editor copy under `%LOCALAPPDATA%\IMAGEIN\Explorer\<hash>`. The [first-level Windows 11 extension](explorer/README.md) uses a separate Rust COM DLL. It checks for one supported filesystem item, then launches the adjacent editor with `--portable --quick` and a separate path argument. The image engine stays out of the menu handler. The [package manifest](modern/AppxManifest.xml) connects the verb to the DLL. Avoid enabling both commands.

The independent tray process offers **Open IMAGEIN**, **Open image…**, **Start with Windows** and **Exit tray**. Closing the editor releases its image data. Exiting the tray leaves open editors and the sign-in preference alone.

The GitHub build checks for releases using a short-lived [WinHTTP worker](src/desktop/updates/http.rs). It considers up to 20 recent releases, skips drafts and compares semantic versions. Preview builds include newer prereleases. The Store prototype excludes this client, tray startup and classic registration. [Packaging and distribution channels](tools/PACKAGING.md) are separate from the image engine.

</details>

## Privacy and removal

**No account or analytics.** IMAGEIN processes files locally. A reused original retains its metadata, which can include GPS. New encodes may omit metadata or color profiles and convert 16-bit samples to 8-bit. IMAGEIN does not perform ICC color conversion.

- **Updates.** Normal full-editor launches, including `--portable`, may contact the [GitHub Releases API](https://api.github.com/repos/pyrosensei/IMAGEIN/releases) over HTTPS. GitHub sees the connection IP and a fixed app name. The request includes no picture, path or user identifier. The tray, sign-in and right-click launches skip automatic checks. Compact can show a cached notice. Both layouts have an **Updates** button at the top.
- **Your choice.** Turn off **Updates → Check automatically once a day** to persist that preference. A manual check can still contact GitHub. `--offline` disables both for the session. **View release on GitHub** opens the [official releases page](https://github.com/pyrosensei/IMAGEIN/releases). You choose what to download. IMAGEIN never runs an installer or updates itself.

**What if I’m offline when a release comes out?** You can still edit and save pictures. IMAGEIN can show a newer version it found earlier, but it needs a connection to discover a new [GitHub release](https://github.com/pyrosensei/IMAGEIN/releases). Pushing a commit alone does not trigger a notice.

Reconnecting does not start a check. To check right away, choose **Updates → Check for updates** in either layout. If you started with `--offline`, reopen without that flag first. Otherwise, with automatic checks enabled, the next full-editor launch at least 24 hours after the last attempt can check again. A failed attempt counts toward that interval.

<details>
<summary><strong>Update, move, reset or remove the standalone app</strong></summary>

1. If you enabled the classic command, remove it in **File Explorer** inside IMAGEIN before moving or deleting the app. Remove an older classic command with the build that registered it. A separately installed Windows package has its own uninstall process.
2. Uncheck **Start with Windows** in the tray before moving or deleting the executable. Choose **Exit tray** and close the editors. For an update in place, extract the new version to the same directory and refresh the classic command if needed.
3. To uninstall the standalone app, delete the extracted program files. Keep your photos, exports and recovery copies. IMAGEIN leaves your default viewer alone.

The sign-in command uses the current user's **IMAGEIN** Run value and the executable's absolute path. A `StartupInitialized` marker under `HKCU\Software\IMAGEIN` remembers that first launch has already happened. Conflicting Run entries are left alone.

After closing the app, removing `%LOCALAPPDATA%\IMAGEIN\Appearance` resets the theme and accent. Removing `%LOCALAPPDATA%\IMAGEIN\Updates` deletes the cached version and attempt time **and turns automatic checks back on**. Neither resets the startup preference.

</details>

## Build from source

<details>
<summary><strong>Where to find things in this repository</strong></summary>

| If you want to… | Start here |
| --- | --- |
| Follow an image from input to verified copy | [Rust library](src/lib.rs) · [Engine notes](docs/ENGINE-0.3.md) |
| Work on the editor, tray or update notices | [Windows desktop](src/desktop/) · [Desktop checks](docs/DESKTOP.md) |
| Understand Windows 11 right-click support | [Explorer command](explorer/) · [Package identity](modern/) |
| Reproduce a result or measure quality | [Command-line examples](examples/) · [QA scripts](tools/qa/) · [Benchmark data](docs/benchmarks/) |
| Prepare a release | [Packaging tools](tools/PACKAGING.md) · [Release checklist](docs/RELEASE.md) |
| Compare the original designs with the current app | [Historical notes](docs/archive/) · [Screenshots and earlier demo](docs/media/) |

</details>

Use PowerShell 7, stable Rust for `x86_64-pc-windows-gnu` with Rust LLD, and LLVM-MinGW with its C compiler and `windres` on PATH. The tested toolchain used Rust 1.100.1. The [linker configuration](.cargo/config.toml) targets GNU x64. Run from the repository root.

```powershell
$env:IMAGEIN_CHANNEL = 'stable'
cargo fetch --locked
cargo test --release --locked --offline --lib --bin IMAGEIN
cargo build --release --locked --offline --bin IMAGEIN --examples
.\target\release\IMAGEIN.exe --offline --portable '.\docs\Field School.png'
```

The channel setting matches the official 0.3.3 downloads. Omitting it in a clean shell builds with preview notices enabled. The desktop executable is `target\release\IMAGEIN.exe`. Older development folders may also contain `fits.exe` from the project's former name, Fits. The Windows ZIP contains only `IMAGEIN.exe` and documentation.

### Try the engine

Reproduce the demo without opening the editor. Use a new output directory each time.

```powershell
$evaluate = '.\target\release\examples\evaluate.exe'
& $evaluate .\pass-demo '.\docs\Field School.png' auto '50,35'
Get-Content .\pass-demo\results.csv
& $evaluate .\width-demo '.\docs\Field School.png' auto none --width=720
```

Use `jpg`, `png` or `webp` in place of `auto` for a required format. `--keep` prevents automatic shrinking. `--lossless` requires identical upright pixels. See the [evaluator](examples/evaluate.rs), [desktop checks](docs/DESKTOP.md), [engine experiments](docs/ENGINE-0.3.md) and [release checklist](docs/RELEASE.md).

**Open source under the [MIT License](LICENSE).** [Contribute](CONTRIBUTING.md) · [Report an issue](https://github.com/pyrosensei/IMAGEIN/issues) · [Credits](CREDITS.md) · [Third-party notices](THIRD-PARTY.txt)

## Demo

**22 seconds in IMAGEIN 0.3.2** &nbsp; · &nbsp; Windows x64 &nbsp; · &nbsp; [Play GIF](docs/media/demo.gif) &nbsp; · &nbsp; [Current editor](docs/media/editor-dark.png) &nbsp; · &nbsp; [Open the saved file](docs/media/field-school-35kb.webp)

This recording shows the previous layout. In 0.3.3, choose Auto, JPG, PNG or WebP directly in the format row. Watch the 50 KB preset produce a 47,928-byte preview. Changing the limit to **35 KB** brings it down to **34,144 bytes**. The recording compares the small print at 100%, pans across the reference code and saves a separate WebP. The original PNG’s SHA-256 stayed unchanged.

<picture>
  <source media="(prefers-reduced-motion: reduce)" srcset="docs/media/editor-dark.png">
  <img src="docs/media/demo.gif" width="100%" alt="Recorded IMAGEIN session with a fictional student pass. Choose 50 KB, enter 35 KB, compare at actual size, pan across the text and save beside the original. The result reads Saved and verified.">
</picture>
