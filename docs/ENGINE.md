# Fits 0.2.0 image engine

Historical results. The [current backend notes](ENGINE-0.3.md) describe the 0.3 evaluator. The frozen 0.2 evaluator for this comparison is in `.lab\baseline-0.2.0\bin` in the development workspace.

Backend checkpoint, 14 December 2026. The executable for these tests is `target\release\examples\evaluate.exe`. The desktop package in `dist` remains at 0.1 pending UI review.

## Reproduce a fit

Use a Windows x64 PowerShell session in Fits. This workspace has Rust 1.100.1 for x86_64-pc-windows-gnu, LLVM-MinGW including windres, and cached locked dependencies. The local script selects them for this shell. A new checkout needs its own toolchain, Rust's rustfmt and Clippy components, and Cargo's initial dependency download. The checked-in Cargo configuration selects Rust LLD.

```powershell
. .\local.ps1
cargo fmt --check
cargo clippy --locked --offline --release --lib --examples -- -D warnings
cargo test --locked --offline --release --lib
cargo build --locked --offline --release --lib --examples

$evaluate = ".\target\release\examples\evaluate.exe"
& $evaluate .\pass-check ".\docs\Field School.png" auto 137
& $evaluate .\photo-check .\.lab\Flowers.jpg 'auto,jpg,webp' 200
& $evaluate .\full-size .\.lab\Flowers.jpg auto 200 --keep
& $evaluate .\fixed .\.lab\Flowers.jpg jpg 200 --q=90
```

Give each invocation a **new output directory** with an existing parent. The first example works with the fictional pass included in this repository. Substitute another local file for the private phone photo. Inspect `results.csv` and `errors.csv` in each directory. Reuse rows point at their original. The evaluator returns a failure for an unsatisfied single-file request, even if other entries succeeded. Suite mode collects expected refusals separately.

## What a request means

- One still JPEG, PNG or WebP. Decode by contents, apply EXIF orientation once, cap input at 64 MiB, 32 million pixels and 8,192 pixels on each axis. Re-encoding uses 8-bit color without embedded metadata or color profile conversion. A reused original retains its metadata.
- Maximum size is exclusive. Use decimal KB or MB, e.g. `137`, `"200 KB"` or `"1.5 MB"`. The engine accepts 1 KB through 100 MB with whole-byte precision. A 200 KB copy must be at most 199,999 bytes. No padding, minimum or range.
- Auto reuses a compatible original below the limit. Use `--fresh` to re-encode. Choose `jpg`, `png` or `webp` explicitly if the form requires it. Auto can choose WebP, which some forms reject.
- `--keep` locks the upright pixel dimensions. Optional `--width=600` and `--height=800` are upper bounds. Fits preserves aspect ratio, never crops or enlarges, and rejects contradictory bounds. Automatic resizing stops at a 256-pixel long edge, or a smaller source or explicitly requested bound.
- `--q=1` through `--q=100` fixes the encoder setting and requests a new copy. Use JPG or WebP to control the codec. Auto with a fixed setting uses WebP. Higher settings may cost resolution. PNG rejects this option. The number has no interpretation as a percentage of original quality.
- Explicit PNG tries full color, then a reduced palette for opaque images. A reduced palette can change colors. It requires `--resize-png` to shrink further for the byte cap. PNG and WebP preserve transparency. Only `jpg --white` can flatten it. An infeasible request produces no image.

## Design and trade-offs

[Local comparison in Squoosh](https://github.com/GoogleChromeLabs/squoosh) informed the decoded proof. [TinyPNG's selective color reduction](https://tinypng.com/) informed the indexed PNG path. Fits uses a bounded Wu histogram from quantette and checks sampled edge and color error before accepting an indexed image in Auto. For eligible artwork, this can avoid a much slower lossy search.

[Optimized JPEG encoding](https://github.com/mozilla/mozjpeg) and [JPEGli's work on perceptual coding](https://opensource.googleblog.com/2024/04/introducing-jpegli-new-jpeg-coding-library.html) motivated testing quantization, resolution and chroma together. Fits uses mozjpeg-rs with optimized Huffman coding, PSNR-HVS-M tables for ordinary rates and full chroma for graphics. Colorful photos with at least one byte per three pixels use full chroma and Annex K tables. The lower-rate camera path uses 4:2:0. Large images are sampled using small full-resolution tiles. Final resizing uses alpha-aware Lanczos3 plus a bounded luminance correction on opaque photos only.

[The WebP encoder](https://developers.google.com/speed/webp/docs/cwebp) has approximate size targeting. Fits instead measures complete encodes and refines a bounded set of quality or dimension trials. The Rust engine links libwebp through libwebp-sys, including its C codec. It uses method 6 for lossy photos and also supports lossless and near-lossless WebP. Auto favors WebP for tight photo budgets and optimized JPEG at medium rates. When dimensions are locked, Auto first estimates whether full-size JPEG would require heavy quantization. This search can miss a better candidate or decline a technically possible but very degraded copy.

A session uses one worker, one pending request and one pending answer. Edits invalidate the old proof and any queued save. Original and result buffers use shared ownership and opaque images use three channels. Only the exact bytes that produced the verified decode can be saved. Saving checks the source path and SHA-256, exclusively creates a sibling staging file, reopens it, compares the bytes and decoded pixels, then uses a non-replacing Windows move and verifies the final file. Competing sibling names get numbered suffixes. A failed final verification reports an error and leaves the committed file in place. Explorer registration tests use an isolated substitute. No live registration was performed.

## Results

The [complete Auto comparison](benchmarks/engine-results.csv) covers four inputs at five identical byte ceilings. The release library passed 17 tests. Across Auto, JPG, PNG and WebP, the final run produced 57 new files, reused 12 originals and correctly stopped six PNG requests requiring resizing and five transparent JPEG requests lacking permission. The evaluator reopened all accepted results and compared them with the decoded proofs. A second decoder, Pillow, verified format, extension, sizes, orientation-adjusted dimensions, alpha and hashes. The input hashes were unchanged.

The projected size is never used as the reported byte count. The upright 1,970 × 4,160 phone photo produced these Auto results.

| Maximum | Output | Bytes | Pixels | v0.1 → v0.2 score at source size | At 1,080 long edge | Warm fit |
|---|---|---:|---|---:|---:|---:|
| 50 KB | WebP | 49,974 | 609 × 1,285 | 17.66 → 29.04 | 69.66 → 75.28 | 295 ms |
| 100 KB | WebP | 96,122 | 975 × 2,058 | 42.52 → 48.86 | 80.78 → 83.96 | 424 ms |
| 137 KB | WebP | 131,048 | 1,208 × 2,550 | 50.82 → 56.15 | 84.01 → 86.53 | 592 ms |
| 200 KB | JPG | 199,718 | 1,537 × 3,246 | 58.33 → 64.14 | 86.22 → 89.55 | 304 ms |
| 500 KB | JPG | 482,244 | 1,970 × 4,160 | 73.35 → 78.83 | 91.06 → 93.17 | 454 ms |

At 200 KB, locking dimensions produced a 198,792-byte WebP, scoring 64.27 versus 57.86 for locked JPG. With resizing allowed, fixed JPG Q80 produced 993 × 2,097 and Q90 produced 736 × 1,555. Fixed WebP Q90 took 1.99 s in one run. Explicit PNG needed permission to resize, then produced 544 × 1,148 in 160 colors. Format and dimension restrictions matter.

The fictional pass at 137 KB used a 129,917-byte, 214-color PNG at 1,024 × 656. Its score rose from 77.47 to 88.50. The 200 KB screenshot scored 86.58 versus 85.84 and took 196 ms to fit. The signature reused its 6,562-byte transparent PNG. The explicit lossless WebP was 3,102 bytes. Two additional 200 KB samples improved at source size after tuning. A 9 MP lake photo went from 53.56 to 56.04 and a colorful 512 × 512 PNG went from 92.10 to 93.56.

### How to interpret this

SSIMULACRA2 scores use the separate fast-ssim2 0.10.1 tool with Pillow Lanczos on matching grids. Higher is better. Auto beat 0.1 on both grids for all 15 comparable photo, pass and screenshot cases. These samples informed tuning. The scores do not guarantee readability or acceptance. The 50 KB photo still loses fine texture. A local gradient projection at 500 KB fell from 0.812 to 0.750 even though the overall score rose. At 200 KB it rose from 0.495 to 0.621.

Warm times are medians of three repeated release runs on Windows 11 build 26200, Intel Core i5-13500HX. The 200 KB photo took 64 ms to open, 304 ms to fit including proof decode, and 41 ms to save including verification. Fit timing excludes opening, saving, process launch and extra QA checks. No cold-cache timing is claimed. All 69 accepted results matched the measured output hashes after the final settings changes.

Before the UI pause, two development builds settled at 59.9 MiB working set on the full photo, compared with 277.7 MiB for the 0.1 desktop baseline. Peak was about 128 versus 333 MiB. These are earlier desktop process measurements. The final backend evaluator exits after verification and has no idle window.

### Local evidence

In the development workspace, `.lab\v02\final` holds the final matrix. `.lab\v02\quality.csv` includes the previous outputs, both viewing sizes and a separate edge diagnostic. The `*-detail.png` strips in `.lab\v02` show source, 0.1 and 0.2 from left to right. Independent audits are recorded in `.lab\v02\validation.txt`. To repeat the local comparison, install Pillow and NumPy in the QA environment and run the following with the existing private fixtures and archived baseline.

```powershell
.\tools\qa\review.ps1 -Baseline ..\review\quality\run-20261214-200507 -Output .lab\review-new
```

The QA metric and Python packages are separate from the application. The local phone test uses [Couple of flower](https://commons.wikimedia.org/wiki/File:Couple_of_flower.jpg) by சசிகுமார் காமராஜ் under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), oriented, resized, cropped for comparisons and recompressed. The private photos and comparison crops stay outside release assets.
