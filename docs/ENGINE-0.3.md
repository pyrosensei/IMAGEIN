# IMAGEIN 0.3.0 backend

See [current desktop and uncapped export checks](DESKTOP.md) for later changes.

**Local engineering checkpoint • 14 December 2026 • Windows x64**

The desktop preview in `dist` is still 0.1. No new desktop release, Explorer installation, signing or publication took place. The window and its accessibility, launch, idle and close behavior need a separate UI review.

**Identity check, 15 December 2026.** The current package is `imagein`, the Windows target is `IMAGEIN` and the executable is `IMAGEIN.exe`. The 14 December results below refer to the frozen 0.3 checkpoint under the previous project name. All 62 entries in its source manifest match the saved snapshot in `.lab\imagein\before\0.3.0-source`. The new build passed 78 release tests including two additional Explorer fixture tests. Its evaluator reproduced all 57 fresh files byte for byte, 12 original reuses and 11 expected refusals, and passed the separate 16 contracts. The local logs are under `.lab\imagein`. These measurements concern the engine. The [new desktop plan](FRONTEND.md) is still under review.

**Measured result.** At a strict 200 KB limit, the Flowers copy is 198,474 bytes. The session reached a verified save in 310 ms with 72.50 MiB peak working set, down from 393 ms and 114.97 MiB in 0.2. A fresh fictional invoice fit in 37,362 bytes with every pixel retained. The 30 KB stress case still merges colors. Six of 112 comparisons lost a small amount on one or both viewing grids.

The [quality table](backend-0.3.csv) contains both versions' sizes, settings, dimensions, scores, detail measurements and output hashes for 112 successful pairs. [Process medians](backend-0.3-cost.csv) and [session medians](backend-0.3-session.csv) cover CPU, elapsed time, peak and retained memory. The images stay local. [Earlier 0.2 comparisons](ENGINE.md) remain available.

## Run it

Use a new output directory on each run. The supplied Windows development workspace includes Rust 1.100.1, the GNU x64 target, LLVM-MinGW, Rust LLD and cached locked dependencies. `local.ps1` selects this toolchain for the current shell. A clean checkout needs its own GNU x64 Rust toolchain, MinGW with a C compiler and windres, rustfmt and Clippy. Run `cargo fetch --locked` once before building offline.

```powershell
# From the project root on this PC
. .\local.ps1
cargo fmt --check
cargo test --release --locked --offline --lib
cargo clippy --release --locked --offline --lib --examples --all-features -- -D warnings
cargo build --release --locked --offline --lib --examples
$fit = '.\target\release\examples\evaluate.exe'
& $fit .\pass-demo '.\docs\Field School.png' auto 200
Get-Content .\pass-demo\results.csv
```

For the local QA files use the following commands. Replace the filenames with your own still images on another machine.

```powershell
& $fit .\flowers-check .\.lab\Flowers.jpg auto '50,100,137,200,500'
& $fit .\original-grid .\.lab\Flowers.jpg auto 200 --keep
& $fit .\as-jpeg .\.lab\Flowers.jpg jpg 200 --q=80
& $fit .\exact-pixels .\.lab\Flowers.jpg jpg '2 MB' --lossless
& $fit .\sheet .\.lab\v03\text-holdout\slip.png auto 50
& $fit .\portrait .\.lab\Flowers.jpg jpg 200 '--crop=120,500,1500,2000' --exact=600x800
& $fit .\square '.\docs\Field School.png' png 500 --exact=512x512 --pad=transparent
```

`results.csv` gives actual paths, bytes, decoded dimensions, format, reuse status, setting, timing and SHA-256. `errors.csv` describes refusals. `phases.csv` records header, read, decode, sample, resize, trial counts, encoding, comparison, proof, thumbnails, verification, release and change flags. These timers can nest. `retained_pixels` is the number of bytes of thumbnail storage. A single-file invocation returns failure if any request failed. `--suite` collects expected refusals without failing the whole run. There is no replacement switch in this example.

## What a successful result means

- The maximum is **exclusive**. 200 KB allows 199,999 bytes. Decimal KB and MB resolve to whole bytes from 1 KB through 100 MB. No exact file length, minimum, artificial file padding or assurance that another form rule passes.
- Auto reuses a fully decoded, compatible, correctly named original if it fits and no requested edit requires conversion. It returns the source path, preserving the original bytes and metadata. `--fresh` requires a new file. An unchanged source may retain GPS, profile and other metadata. Fresh encodes usually remove metadata and may lose a profile. IMAGEIN does no ICC color conversion.
- Choose `auto`, `jpg`, `png` or `webp`. Explicit formats stay fixed. `--q=1` through `--q=100` set a codec parameter for JPEG or lossy WebP. With Auto, fixed Q selects WebP. Q80 and Q90 are settings, never percentages of detail. A locked Q can require fewer pixels. `--keep` forbids changes in dimensions. PNG may reduce colors, but additional shrinking for a byte budget requires `--resize-png`. A restrictive combination can fail.
- `--lossless` requires identical upright samples at original dimensions. It refuses a conflicting quality setting, edits, unsupported depth or profile conversion, or an insufficient budget. The data may be repacked or metadata removed. A reduced palette is labeled with its color count. Fully lossless codecs after edits or depth conversion are reported as re-encoded. The original bytes are the only way to preserve everything.
- `--width` and `--height` set upper bounds. `--crop=X,Y,W,H` uses a caller-selected rectangle in upright pixels from the top left. `--exact=WxH` locks the final canvas. A mismatched aspect ratio or smaller input requires an appropriate crop or explicit `--pad=white`, `--pad=RRGGBB` or `--pad=transparent`. Extra odd pixels go right and down. No inferred crop, enlargement or stretch. A bounded crop view keeps the resize filter from reaching hidden pixels outside the selection.
- Opaque JPEG requires explicit `--white` if the selected region or new padding has transparency. Check this before resizing, including very faint 16-bit transparency. Transparency outside the selected region does not count. A compliant 16-bit original is preserved. Conversion to 8-bit is flagged and partial alpha is mapped to 1–254. For PNG and WebP the candidate captures a digest of the actual resampled alpha plane. The decoded output must match, including when dimensions change. Resampling itself can average out very small features.
- New inputs are limited to 64 MiB inclusive, 32 million pixels and 8,192 pixels per side. The exclusive upload ceiling is independent. `Proof::exceeds_input_limit()` and `exceeds_input_limit` in the phase report flag verified files over 67,108,864 bytes. A future confirmation, particularly before replacement, needs to warn that IMAGEIN cannot reopen that output as a new input.

## Integrity and the worker lifecycle

`Source::inspect` reads a bounded file, checks its header and stores the path, digest and upright geometry. This alone never authorizes reuse or a save. `Source::prepare` checks the source again, decodes once for the ordinary job, fits the request and decodes the selected output. The worker yields the source and proof previews, exact encoded bytes and decoded-pixel digest. An over-budget full-size attempt can require reopening the source to resize. Native detail requests can transiently decode a full image.

`jobs::Session` holds at most one active job, one pending request and one result. Workers drain the queue and exit. An edit invalidates the proof and any queued save immediately. The future host calls `begin` after input settles or on explicit intent. A change of destination revokes an earlier queued sibling copy. Cancellation is cooperative between operations, in scan checks and at codec callbacks. An in-progress codec call can delay it. A cancelled or failed save cannot reactivate the preview of a changed source. An already committed save finishes verification or recovery.

The normal path creates a new sibling or an explicitly chosen new filename. It locks and rechecks the source, stages bytes in the destination folder, flushes them, compares actual length and 64 KiB blocks through EOF, and decodes the identical immutable bytes to check format and pixel digest. It verifies again under the file handle after the no-overwrite rename. The evaluator reopens the committed path as a separate check. A failed staging operation can remove only its own staged file.

`SaveIntent::Replace` is separate. It requires explicit consent bound to the current proof, verified recipe, source digest, path and Windows file identity. It is limited to fresh same-format output. It refuses read-only and reparse-point targets. It keeps a separate original recovery file and attempts restoration if commit or final verification fails. These two renames are not a power-loss-atomic transaction. An interruption can leave the original at its recovery name. Replacement testing used disposable local files only. Network drives and forced power loss were not tested.

### Validation and orientation

One bounded IFD0 parser supplies upright orientation for JPEG, PNG and WebP, previews, crop, proof and export. It handles both TIFF byte orders, PNG eXIf before image data or after the last IDAT, and WebP EXIF with or without the six-byte Exif prefix. Malformed or conflicting orientation metadata returns an explicit unsupported result. Unused optional fields do not trigger rotation. Reuse preserves the tag. A pixel re-encode emits upright pixels without a stale tag. Coefficient-preserving JPEG repacks retain the required orientation.

The old gray areas were reproduced by deliberately cutting disposable JPEGs. A permissive decoder could supply pixels for missing data. Even strict decoding with a reinserted end marker missed some cuts. IMAGEIN now walks the Huffman stream before a strict zune-jpeg decode of borrowed bytes. It checks component grids, restart order and intervals, stuffing, scan bounds, required bits, DC before AC, spectral bands, successive approximation and EOB runs. Progressive AC refinement needs one 64-bit nonzero mask per visited block. The mask is released before RGB decoding. There is no second raster or automatic repair.

Supported JPEGs use 8-bit Huffman sequential or progressive coding with supported grayscale, three-component and four-component layouts. A resource guard rejects more than 100 scans as unsupported. A valid short progression can stop after initial DC for all components. A cut exactly at a legal scan boundary followed by a proper end marker may be indistinguishable from that intentional short image. These checks cannot detect every change to a still-decodable image.

PNG checks chunk extents and CRCs through IEND, including ancillary chunks. WebP checks the declared RIFF extent, chunk lengths and padding. Trailing bytes outside a complete RIFF are ignored for parsing. Animated images are refused. Ambiguous orientation and unsupported coding are distinguished from incomplete data where the parser can identify the difference.

Relevant implementation references include [T.81, especially Annex G](https://www.w3.org/Graphics/JPEG/itu-t81.pdf), libjpeg-turbo's [sequential bit reader](https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/src/jdhuff.c#L355-L373) and [progressive decoder](https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/src/jdphuff.c#L93-L145), [PNG eXIf](https://www.w3.org/TR/png-3/#11eXIf) and [WebP RIFF](https://developers.google.com/speed/webp/docs/riff_container).

## Why quality and memory changed

**JPEG.** The first experiment changed only the stock mozjpeg-rs 0.9.2 DC trellis setting on photos. AC trellis and optimized Huffman stayed on. On the Windows evaluator the median 500 KB peak working set fell from 144.10 to 96.65 MiB for Flowers and from 156.32 to 104.40 MiB for Lake. CPU fell from 594 to 469 ms and 391 to 328 ms respectively. Source-grid scores changed by +0.0083 and −0.0847. These were early controlled measurements. The later complete pipeline figures below include further changes.

The final photo path uses PSNR-HVS-M tables at 4:2:0 and retains wide color detail at high byte budgets with 4:4:4 Annex K tables. Small high-rate images up to 1 MP retain DC trellis. A colorful 512 × 512 image measured 93.56 versus 93.51 without it for roughly 3 MiB extra. Progressive text has its own settings. When a large photo is staying full size, only two rows of full-resolution chroma are needed for the color conversion. The resulting planes can be reused for Q trials after releasing RGB. The [upstream encoder](https://github.com/imazen/mozjpeg-rs/blob/354e1faf816f25e686b369b2b416b7f9fe755d71/src/encode.rs#L2969-L3005) is unpatched. There is no diagnostic streaming encoder or fixed-Huffman shortcut.

**Near the limit.** For a compatible JPEG within 20% of its source size, try a smaller container with the same compressed scans. Eligible single-scan baseline JPEGs can also be Huffman-optimized without changing the quantized coefficients. The decoded result must match every upright source sample. The 2,036,705-byte Flowers photo produced a 1,847,002-byte JPEG for the 2 MB lossless request. A 200 KB lossless request failed. PNG can try a bounded truecolor or indexed lossless pass. [Caesium's JPEG handling](https://github.com/Lymphatus/libcaesium/blob/main/src/jpeg.rs) was a reference for keeping this separate from lossy recompression.

**Search.** Up to 49 distributed 80 × 80 tiles estimate viable sizes. At close medium photo budgets, two JPEG scale and quality estimates are decoded and compared at the same grid. A full-size WebP estimate also competes when plausible. The inexpensive score penalizes color and brightness error, changes to edges and halos. Measured full encodes decide eligibility. Each refinement considers at most ten Q trials, with fallback to the best already measured feasible result. Format and Q locks remain authoritative. Search is bounded, so a refusal does not prove that every encoder in existence would fail.

**WebP.** Lossy photo trials keep [libwebp method 6](https://developers.google.com/speed/webp/docs/cwebp). In an earlier paired experiment, using method 4 throughout made Flowers 100 KB quicker but lowered the score from 48.86 to 48.32. Trial method 4 with final method 6 used 703 versus 563 ms of CPU for the same 96,122 bytes on Flowers 100 KB. On Lake 200 KB forced WebP, it saved CPU but scored 50.18 versus 51.84. The graphics and lossless paths have separate effort settings.

**Small colored type.** Under the ordinary cost guards, a dense grid of small text could skip the viable lossless codecs. Small opaque graphics up to 2.5 MP now check at most 32,768 sampled pixels. Flat repeated areas plus a small palette or dominant color allow a bounded exception. Auto first tests a cheap exact indexed PNG where applicable, then lossless WebP. An exact palette is determined across the actual image. The proof verifies the decoded pixels before labeling it lossless. If those fail, reduced palettes can keep resolution. Up to three reduced WebP palettes compete with a normal lossy option when worthwhile. Color and luma stroke differences are measured in both axes on aligned pixels, without bridging rows. Large blank regions cannot dilute the stroke score. One heavy alternative runs at a time. This is selective and can miss other compressible images.

**Resampling.** Keep alpha-aware Lanczos3 in encoded color space. On a synthetic 4,096 × 2,048 test at 2× reduction, eight alternating warm runs measured 14.70 ms for 8-bit encoded versus 62.28 ms for linear-light 16-bit. Known buffers were 42 versus 108 MiB, distinct from process peak. The black one-pixel stroke contrast went from 114 to 59, the white stroke from 114 to 178, and a half-covered edge from 128 to 188. Linear light better represents mixed light, at a real cost for dark text and CPU. Smooth ramp error was close in this test.

**Previews.** [qlite's WIC code](https://github.com/DavidMoffatt-web/qlite/blob/main/src/win/wic.rs) and [Microsoft's scaled-source API](https://learn.microsoft.com/en-us/windows/win32/api/wincodec/nf-wincodec-iwicbitmapsourcetransform-copypixels) informed an optional JPEG thumbnail path. WebP can use libwebp scaling. PNG falls back to full decode. Approximate thumbnails authorize no saves. The current session keeps at most two 384-pixel-long-edge previews, plus one immutable encoded result if needed, with no resident helper. Scoped jobs released enough memory in the tests to avoid requiring IPC or a second process.

## Image results

Pillow 12.2.0 independently reopened both sides. The offline Rust [fast-ssim2](https://docs.rs/fast-ssim2/0.10.1/fast_ssim2/) tool estimates [SSIMULACRA2](https://github.com/cloudinary/ssimulacra2) on matched Pillow Lanczos grids, one at upright original size and one with the long edge capped at 1,080. Higher is closer on that metric. Scores can be negative, and they are not quality percentages. A color change or a single illegible digit can matter even with a high score. The offline metric stays out of the app.

The 80-request core matrix covers four images, four format choices and five ceilings. Each version passed 69 requests and refused the same 11. Five require flattening consent and six require permission to reduce PNG dimensions. Lake and the small colorful photo add another ten Auto cases. The independent unit and command checks also cover fixed Q, lossless, exact dimensions, crop, padding, a strict equality boundary, reuse, transparent backgrounds and a deliberately impossible request.

### Flowers • 1,970 × 4,160 upright • Auto

| KB | 0.3 output | Bytes | Width × height | Source score, 0.1 → 0.2 → 0.3 | 1,080 score, 0.2 → 0.3 |
|---:|---|---:|---|---|---|
| 50 | WebP Q77 | 49,974 | 609 × 1,285 | 17.66 → 29.04 → 29.04 | 75.28 → 75.28 |
| 100 | WebP Q78 | 96,122 | 975 × 2,058 | 42.52 → 48.86 → 48.86 | 83.96 → 83.96 |
| 137 | WebP Q78 | 131,048 | 1,208 × 2,550 | 50.82 → 56.15 → 56.15 | 86.53 → 86.53 |
| 200 | JPEG Q56 | 198,474 | 1,451 × 3,064 | 58.33 → 64.14 → 64.97 | 89.55 → 90.29 |
| 500 | JPEG Q75 | 482,663 | 1,970 × 4,160 | 73.35 → 78.83 → 78.84 | 93.17 → 93.18 |

The 0.1 figures come from [the earlier run](ENGINE.md). The 50, 100 and 137 KB results match the 0.2 bytes exactly. At 200 KB the prior JPEG was Q51 at 1,537 × 3,246. The new compromise retains 54.2% of the source pixel count versus 60.9%. I slightly preferred the new central pollen in a randomized left/right crop. Both lose fine texture and show some blocks. The crop's gradient projection actually fell from 0.6206 to 0.6149, with gradient RMSE 8.375 → 8.423. A person who values original dimensions can use Auto with `--keep`. That gave a full-size 198,792-byte WebP, scores 64.27 / 89.08 and a stronger 0.6904 gradient projection, at higher CPU cost.

The 200 KB screenshot remained a 185,849-byte JPEG. At 50 KB the small reference is thin but legible. The mixed photo/text pass at 137 and 200 KB stayed at 1,024 × 656 in a 129,917-byte indexed PNG. The inspected code reads `RS-2048-7K`. Fine shadow twigs in Lake, knit texture in the colorful photo, grass blades and fine transparent curves still soften at low budgets. I saw no strong winner on the worst small score decreases.

### Text and fixture independence

The first frozen 30-case check covered fur, foliage, a grainy gradient, colored type, transparent lines and a previously compressed, rotated odd-size JPEG. Twenty-five pairs were byte-identical. That check exposed very poor type at 50 KB. The original report remains intact in `.lab\v03\holdouts\final`. That sample became a **development case**. On the final rerun 22 of 30 pairs stayed byte-identical, with the same two small score decreases on the rotated input.

| Input and cap | 0.2 | 0.3 | Full-grid score, 0.2 → 0.3 |
|---|---|---|---:|
| Development type 30 KB | 542 × 339 WebP | 1,433 × 895 four-color WebP, 24,786 B | −3.75 → 37.04 |
| Development type 50 KB | 740 × 462 WebP | 1,433 × 895 exact WebP, 47,642 B | 8.16 → 100 |
| Development type 100 / 137 KB | Full-size lossy WebP | Exact PNG, 85,342 B | 61.96 / 70.92 → 100 |
| Fresh invoice 50 KB | 629 × 760 WebP | 1,200 × 1,450 exact WebP, 37,362 B | 10.40 → 100 |
| Fresh invoice 100 / 137 KB | Lossy WebP | Exact PNG, 81,708 B | 71.61 / 78.04 → 100 |

The separate fictional invoice was hash-locked before scoring. Its first randomized inspection was recorded before opening the key. The preferred side at all three caps matched the exact output. The later safety changes reproduced the same hashes. There was no tuning on the invoice. Both 1:1 and 3× checks showed the 50 KB codes retain individual strokes. At 30 KB in the development case, several green and purple rows become blue. A 45 KB exploratory result used 16 colors in 37,704 bytes with visibly better separation. A text check is still essential if color conveys meaning.

### All negative changes on either score grid

Of the 112 successful pairs, 91 were byte-identical. Six scored lower on at least one grid. Values below are 0.3 minus 0.2. A change of a few hundredths is weak evidence of a perceptual difference. There was no viewer panel.

| Case | Source grid | 1,080 grid |
|---|---:|---:|
| Flowers 100 KB, forced JPG | +0.0424 | −0.0045 |
| Lake 200 KB, Auto | −0.0325 | +0.2311 |
| Lake 500 KB, Auto | −0.0847 | −0.0776 |
| Small colorful photo 50 KB, Auto | −0.0206 | −0.0206 |
| Rotated compressed JPEG 50 KB, Auto | −0.0468 | +0.1410 |
| Rotated compressed JPEG 100 KB, Auto | +0.0005 | −0.0008 |

The CSV includes the per-crop luma gradient projection and RMSE, which can disagree with the full-image metric. A projection close to one suggests retained contrast. Values above one can indicate oversharpening.

## Memory, CPU and verification

Intel Core i5-13500HX, Windows 11 build 26200, x64 release, same hardware for each pair. Each row is a median of five runs per version, alternating order. Processes were newly created with a **warm OS file cache**. No reboot or cold-cache runs. There is no measured desktop launch or idle working set for 0.3. This is a backend checkpoint. Measurements vary across passes.

Windows process counters supply peak working set and peak private commit. `GetProcessTimes` gives process CPU with coarse tick resolution. Direct sampling of private bytes is separate. Very short processes may exit between samples. Elapsed process time includes creation, I/O, decode, failed trials, proof, verification and the evaluator's extra file check. Interpret the quick reuse case cautiously. The evaluator and the headless session are different workloads.

### Actual session without a window

The session uses the production job queue and completion events. The final step starts another open, waits 12 ms, then drops the session, which cancels and joins the worker. The old session can already be fully decoding when cancellation arrives. The newer one may have finished just the cheaper header step. This is lifecycle cost, not a worst-case cancellation latency. Only one process participates.

| Flowers 200 KB | Working set MiB, 0.2 → 0.3 | Private MiB, 0.2 → 0.3 |
|---|---:|---:|
| Waiting before open | 7.10 → 7.63 | 1.53 → 1.57 |
| Prepared | 55.64 → 9.83 | 49.55 → 2.59 |
| After save | 46.22 → 10.14 | 40.09 → 2.88 |
| After five save cycles | 46.30 → 10.23 | 40.17 → 2.97 |
| After cancellation, single cycle | 8.33 → 9.13 | 1.88 → 1.77 |
| Peak working set and peak private commit | 114.97 → 72.50 | 109.14 → 65.39 |

For this session, median time to prepared fell from 358.80 to 269.92 ms. Open through verified save fell from 392.85 to 310.38 ms. Cumulative CPU at save fell from 390.62 to 312.50 ms. The sampled maximum private bytes were 108.53 → 65.13 MiB. Five cycles peaked at 72.53 MiB for the new build. The final saved session held 10.23 MiB of working set. Flowers 500 KB measured 144.23 → 58.39 MiB peak through save and 63.30 → 13.93 MiB retained. Lake 500 KB measured 156.44 → 62.33 MiB peak through save and 60.30 → 10.11 MiB retained.

The headless photo cases meet the provisional 80 MiB working target and 15 MiB waiting target. Neither is guaranteed for all images or a real window. The screenshot at 200 KB grew from 35.54 to 36.97 MiB peak, although retained working set fell from 15.16 to 9.90 MiB. Empty-session and some post-cancel figures rose slightly. A large encoded result remains in memory while a proof is needed. The 28.8 MP boundary test is outside the typical 8 MP budget.

### Fresh evaluator processes, warm cache

| Case | CPU ms, 0.2 → 0.3 | Wall ms, 0.2 → 0.3 | Peak working set MiB, 0.2 → 0.3 |
|---|---:|---:|---:|
| Flowers 50 KB | 406 → 266 | 438 → 292 | 56.94 → 57.63 |
| Flowers 100 KB | 547 → 391 | 571 → 407 | 56.94 → 57.63 |
| Flowers 137 KB | 719 → 516 | 750 → 533 | 56.94 → 57.63 |
| Flowers 200 KB | 453 → 328 | 457 → 372 | 114.86 → 72.43 |
| Flowers 500 KB | 625 → 547 | 674 → 574 | 144.13 → 58.28 |
| Lake 200 KB | 594 → 406 | 628 → 383 | 112.39 → 76.77 |
| Lake 500 KB | 406 → 406 | 443 → 443 | 156.34 → 62.20 |
| Flowers 200 KB, keep dimensions | 859 → 906 | 885 → 919 | 81.21 → 57.62 |
| Screenshot 200 KB | 250 → 266 | 277 → 309 | 35.43 → 36.84 |
| Pass 137 KB | 63 → 78 | 85 → 94 | 12.73 → 13.43 |
| Transparent original 200 KB | 16 → 16 | 36 → 38 | 3.39 → 2.57 |
| Development type 30 KB | 313 → 531 | 346 → 534 | 16.91 → 42.11 |
| Development type 50 KB | 406 → 125 | 431 → 154 | 16.91 → 42.11 |
| Development type 100 KB | 547 → 47 | 556 → 85 | 20.12 → 16.58 |
| Development type 137 KB | 422 → 78 | 458 → 113 | 19.89 → 16.85 |

These totals include failed attempts. At 30 KB the text path made 13 encode attempts across formats and quality trials. It retained the grid but used more CPU and peaked 25.20 MiB higher. At 50 KB exact WebP also costs additional peak memory but finishes much faster. Keep-dimensions, screenshot and pass cases all took longer in these runs. The lower photo budgets grew by about 0.7 MiB. The old open timer includes full decoding and the new one measures header and identity. Compare combined work or whole-process times. In particular the new 2.21 ms open for Flowers 200 KB still needs a 266.92 ms fit and 40.43 ms save.

For the 200 KB Flowers fit a separate instrumented suite pass spent 75.3 ms decoding, 44.8 ms sampling, 40.1 ms resizing, 71.1 ms on one complete encode, 9.8 ms comparing candidates, 17.8 ms verifying the proof, 2.1 ms on previews, 36.4 ms verifying file writes and 2.4 ms releasing buffers. Thumbnail storage totaled 419,328 bytes. This phase breakdown is one observation.

A standalone 384-pixel thumbnail check, five alternating runs each, measured 11.82 MiB peak and 67 ms elapsed with WIC versus 57.48 MiB and 133 ms for full JPEG decode on Flowers. Lake measured 11.64 versus 36.80 MiB. Scaled WebP measured 8.30 versus 34.16 MiB. The small PNG pass used the full-decode fallback, 11.07 versus 7.25 MiB externally sampled, 39 versus 44 ms elapsed. Short samples are especially sensitive to time of process exit.

### Safety checks

The final frozen evaluator has SHA-256 `5f9d30110b2a7a8166666f2913a3a1685814a3edaa1c2b40e8c5a38003d81041`. All 112 comparison output hashes matched the prior build after the final safety changes. A separate read-only audit checked 298 result rows across 274 distinct paths, including repeat runs and reuse, plus 100 session saves. Pillow successfully decoded each and all byte checks passed. All six exact text comparisons matched every source pixel. The original 276-file 0.2 baseline, eight desktop and integration source files and six files in `dist` matched their starting hashes.

- 76 release tests. The cases include malformed PNG CRCs through IEND, invalid RIFF bounds and missing padding, valid unknown chunks, complete and incomplete JPEG scans with and without restarts, odd sizes, grayscale and CMYK, mirrored orientations 1–8, opaque selections within transparent images, memory bounds and delayed or cancelled operations.
- 16 evaluator contracts with independent decoding. A 6,562-byte PNG at an exclusive 6,562-byte ceiling was converted to a 3,102-byte WebP. A looser limit reused it. JPEG flattening without consent, impossible dimensions, invalid combinations and insufficient lossless budgets failed without a copy. Source hashes were checked.
- A sparse partial 16-bit alpha value of 65,534 in a 64 × 64 selection still required JPEG consent at 1 × 1. Selecting an adjacent opaque region was allowed. PNG and WebP tests matched resized alpha and refused a simulated mismatch.
- An actual 67,108,864-byte input was accepted and 67,108,865 bytes refused. A synthetic 6,000 × 4,800 noise JPEG of 33,775,464 bytes exported as a verified 85,541,031-byte PNG under 100 MB. The flag was set. Pillow independently loaded it and the SHA-256 matched. IMAGEIN refused to use that larger file as a new source.
- Save tests cover concurrent sibling creation and replacement, revoked destinations, same-length source changes, proof relabeling, interrupted staging, final verification failure, restoring a previous file, read-only files, truncated and extra file data and changed bytes. The tests exercise failure paths on disposable files. They do not emulate a disk controller failure.

## Reproduction notes for the development workspace

The frozen 0.2 evaluator, source, output hashes and corpus are under `.lab\baseline-0.2.0`. The frozen 0.3 evaluator, companion tools, hash manifest, comparison images and raw timings are under `.lab\v03\checkpoint`. The first holdout report is under `.lab\v03\holdouts\final`. The separate text run was first inspected under `.lab\v03\text-holdout\locked-01`. The verified rerun is `locked-02`. In a `blind` crop the left image is always the original. Consult `key.csv` for the two randomized positions after inspecting the sheet.

The fixed-order inspection sheets in `checkpoint\demo\inspect` show source, 0.2 and 0.3 from left to right. The exception is `flowers-200-keep.png`, which compares the source with 0.3 Auto and 0.3 Keep. Files ending in `.zoom.png` show a 3× nearest-neighbor detail.

For a rerun, choose unused directory and run names. These scripts require the private QA data, Python with Pillow and NumPy, and the separate local `tools\metric` build at `target\metric\release\imagein-score.exe`. They do not ship with the executable.

```powershell
cargo build --release --locked --offline --manifest-path tools\metric\Cargo.toml --target-dir target\metric
$run = 'independent01'
$base = ".\.lab\v03\$run"
New-Item -ItemType Directory -Path $base
$fit = '.\target\release\examples\evaluate.exe'
$stock = 'stock=.lab\baseline-0.2.0\bin\evaluate.exe'
$new = "new=$fit"
python -B tools\qa\contracts.py "$base\contracts" $fit
python -B tools\qa\pair_backend.py "$base\verified" $fit
python -B tools\qa\holdouts.py $run --candidate $fit
python -B tools\qa\text_holdout.py $run $fit
python -B tools\qa\lifecycle.py "$base\verified-lifecycle" 'stock=.lab\v03\lifetime02.exe' 'new=target\release\examples\lifetime.exe'
python -B tools\qa\engine_bench.py "$base\verified-bench" $stock $new --matrix main
python -B tools\qa\engine_bench.py "$base\verified-art" $stock $new --matrix type
python -B tools\qa\thumb_check.py "$base\verified-thumbs" .\target\release\examples\thumbnail.exe
python -B tools\qa\score_runs.py "$base\verified-bench"
python -B tools\qa\score_runs.py "$base\verified-art"
python -B tools\qa\report_backend.py $base "$base\reports" --art $run --text $run
```

The [desktop workflow](FRONTEND.md) is in design review. The existing Win32 host has been renamed and built. The proposed interaction remains unimplemented. Before any publication, confirm the owner and license, revisit [third-party notices](../CREDITS.md) and separately test the window, keyboard behavior, Explorer entry point and real idle memory.
