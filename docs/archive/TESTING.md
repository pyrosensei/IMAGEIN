# Verification • 14 December 2026

> Historical notes for an earlier build. See the [current desktop guide](../DESKTOP.md) for the shipped workflow.

Measured locally on a 13th Gen Intel Core i5-13500HX, Windows build 26200, x64 GNU Rust 1.100.1. Results are observations on this machine. No form was contacted.

## Strictly below 200,000 bytes

| Input | Source bytes | Output bytes | Oriented pixels → JPEG | Load through decoded proof |
|---|---:|---:|---|---:|
| OPPO A3s JPEG, EXIF 8 | 2,036,705 | 197,139 | 1970 × 4160 → 1367 × 2886 | 472 ms |
| Fictional pass | 333,672 | 185,826 | 1024 × 656 unchanged | 36 ms |
| Transparent signature | 6,562 | 26,259 | 660 × 200 unchanged | 7 ms |
| Actual app screenshot with small text | 678,095 | 185,811 | 1218 × 785 unchanged | 45 ms |

One optimized engine run per row, after prior testing. These are warm-process file operations including read, orientation, search, resizing if needed and preview decode. They exclude the graphics upload and human interaction. Source files were compared byte for byte before and after. Each copy was read back, decoded and compared to the preview. An independent Pillow decode confirmed the sizes, dimensions, JPEG format and absence of EXIF. The two application drop tests wrote the same bytes as the engine check for the student pass.

- Stored camera dimensions were 4160 × 1970. The resulting portrait was upright with both flowers and the entire frame intact. Fine leaf texture was softened. A 1 KB limit on this photo produced an error with Save disabled.
- At 100% the pass time and reference were readable in both panes. Some texture and small edges softened. The nested screenshot's smallest print needs close inspection. No barcode or OCR acceptance is claimed.
- Transparent input without consent failed conversion. With consent the corner was pure white before encoding and the reopened image showed the full blue script on white. JPEG was larger than the PNG.
- Seven automated tests covered parsing, strict equality, proportional resize, impossible limits and cancellation, alpha consent and reopened pixels, extension rejection and exclusive creation. Release Clippy ran across all targets and features.

## Windows process samples

| Run | Time to first nonzero main window handle | Idle working set | Private bytes |
|---|---:|---:|---:|
| First launch of packaged path, cold proxy | 420 ms | 150.1 MiB | 100.0 MiB |
| Warm 1 | 17 ms | 137.5 MiB | 99.2 MiB |
| Warm 2 | 13 ms | 138.1 MiB | 100.1 MiB |
| Warm 3 | 16 ms | 138.1 MiB | 99.9 MiB |

The first launch was after other builds. There was no reboot or OS cache eviction. True cold-boot performance was not measured. The warm median was 16 ms to a handle, **not** a first-paint measurement. PowerShell polled at roughly 10 ms intervals. Memory was sampled five seconds after detecting an empty window. The process CPU counter showed 0 ms over the last two seconds in each sample, subject to counter resolution. All four processes closed normally. Graphics driver allocations contribute to the working set. Large inputs take more memory.

## App checks and gaps

The opt-in QA build ran the same native eframe window, OpenGL renderer and processing workers. It captured real framebuffer pixels. It injected dropped-file and pointer events at the egui input boundary, selected Compare and clicked a detail. It set a local destination directly for the save worker. The normal release build has no QA hook.

Inspected empty, impossible, consent, saved, light, dark, Dawn, [focus](screens/focus.png), 760 × 556 minimum layout, native 1.25 pixels per logical point and [simulated 1.5](screens/scale.png). A missing plus glyph was replaced. Click-to-zoom and arrow navigation were added after the first comparison clipped the wrong part of the reference line. The rerun centered the lab details. A compact vertical layout restored the gap above Save at 1.5.

Computer Use could identify the window but was not approved to interact with it. Native Windows drag dispatch, manual dialog interactions, OS clipboard paste, a full keyboard-only walkthrough, assistive technology, real monitor changes, other GPUs, signing and clean-machine testing remain unverified. The engine and QA checks do not certify any portal's requirements.

## Repeat locally

Use PowerShell 7 from the project folder with the build prerequisites in README. The optional phone test uses the original file linked in [credits](../../CREDITS.md). Store it as `.lab/Flowers.jpg`. Its SHA-256 is `E666F6DAC2E4CA6B56EE632DB4751040C7FFB1266B606F46F906178D069F7A64`. The check example expects this input. The screenshot harness skips phone scenes when it is absent. Use the default window size and 125% for the calibrated synthetic click.

~~~powershell
./tools/qa/fixtures.ps1
./tools/qa/capture.ps1
cargo run --locked --release --example check -- .lab/new-check
cargo test --release --locked
cargo clippy --release --locked --all-targets --all-features
cargo build --release --locked
./tools/qa/measure.ps1
~~~

Choose a new results directory each run. The QA feature temporarily puts a QA executable in target/release. Always rebuild normally before delivery.
