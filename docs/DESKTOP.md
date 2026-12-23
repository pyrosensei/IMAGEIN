# IMAGEIN desktop checks

## 0.3.3 editor refresh

[Compact](media/compact.png) · [Inspect in Dawn](media/editor-dawn.png) · [Inspect in Dark](media/editor-dark.png) · [Compare at 100%](media/compare.png) · [Appearance](media/appearance.png)

These captures and measurements come from the Windows x64 release build of `293b1cd`, immediately before the version bump. It still reported 0.3.2. The checks used isolated Windows desktops, disposable settings, offline portable launches and the [fictional student pass](Field%20School.png). Verification of the packaged 0.3.3 downloads is a separate step.

### What changed

- Compact shows the source, four KB presets, format choices and measured result together. The main action saves a separate file beside the original. Updates moved to the header.
- Inspect labels Source and Output. After **Source 1:1**, one click on **Compare** restores the split view. The toolbar fits on both sides of the 952 physical pixel breakpoint at 125% scaling. An earlier build overlapped Open and Updates by six pixels there.
- With no file, Open image receives focus. With a file, Maximum size receives focus. Tab reached all 24 controls in the tested layout. Right arrow and Enter selected JPG without saving. The appearance panel previews Light, Dark and Dawn.

### File checks

| Request on the 333,672-byte pass | Observed result | Dimensions |
| --- | --- | --- |
| 35 KB Auto | 34,144-byte WebP preview | 1,024 × 656 |
| 35 KB JPG Q90 | 34,885-byte JPG preview | 529 × 339 |
| 50 KB Auto | 47,928-byte WebP saved and reopened | 1,024 × 656 |
| 50 KB PNG | Stopped and offered smaller dimensions, WebP or a higher limit | Original dimensions protected |
| 137 KB PNG | 129,917-byte indexed PNG saved and reopened | 1,024 × 656 |

Pillow independently decoded both saved copies. Source hashes stayed unchanged. The 90 library, 17 desktop and 2 Explorer tests passed, along with Rustfmt and Clippy. Real windows ran at 125% scaling. A separate QA build simulated 150% and 200%. This pass did not exercise physical monitor switching, a screen reader, sign-in, live Explorer registration or network requests.

### Timing on this PC

Four warm launches of empty Inspect took 41–83 ms to show the maximum field, with a median of 54 ms. Median working set was 28.0 MiB and private bytes were 5.3 MiB. The first observed Compact launch opening a long filename took 709 ms and the repeat took 78 ms. No controlled cold boot was measured.

Across three edits per limit, median time until Save became available was 515 ms at 35 KB and 328 ms at 50 KB, including input delay. Working set peaked at 36.0 MiB across those edits and five zoom cycles. A separate format test peaked at 50.2 MiB. The three-second idle sample showed no additional CPU time at the measurement resolution. Results depend on input and hardware.

## Earlier 0.3.2 update notices

The 0.3.2 executable used the preview channel described in the [release channel and privacy rules](RELEASE.md#release-checks-and-distribution-channels). The 90 library and 12 desktop release tests passed. Local response fixtures covered semantic version ordering, prerelease flags, drafts, malformed and oversized responses, two simultaneous attempts, an offline failure, the 24-hour boundary and an explicit check with automatic checks off. The shell DLL was unchanged from the prior checks.

The release editor ran with disposable per-process settings. A simulated newer cached version appeared in Compact and offered **View release on GitHub**. Equal versions produced no notice. Disabling automatic checks persisted into the next full window. Offline mode disabled check and toggle actions. This exercise made no network request and did not launch a browser. A live GitHub check after publishing remains separate.

The standalone Store prototype did not expose the Updates control or the classic installation buttons. Its executable lacked the GitHub transport, release URL, startup command and classic verb marker. It was tested outside the Store. Package signing, submission and Store-managed updates are separate work.

## 0.3.1 window and appearance checks

The standalone x64 EXE tested here has SHA-256 `103d96a37536841f1ff2774076d33821173ce69614f8c6d34ccc4d4d4cb04aa4`. At 120 DPI (125%), both Compact and the full window reported **IMAGEIN** via GetWindowTextW, including after switching modes. Both returned 20 px small and 40 px large native icons. The package keeps its existing identity. No explicit AppUserModelID override is set. The 39 PNGs in the external Assets folder matched the package copies. All 40 source files in the unsigned MSIX matched the stage.

The release editor was tested off-screen with an isolated settings folder. Dark and Jade selected in the full editor appeared in a subsequent Compact launch. The next full launch restored Dawn and Clay, then wrote Light and Iris. User selections are stored separately under `%LOCALAPPDATA%\IMAGEIN\Appearance`, only on an explicit choice. QA builds, tests and `--timings` runs skip real preferences. To exercise persistence there, set `IMAGEIN_QA_PREFS` to an absolute disposable test folder. Unit tests also covered older editors, malformed files and all twelve combinations. The 90 library tests, 8 desktop tests, 2 shell tests, Clippy and the DLL smoke test passed. A separate live installation check on the development PC confirmed **Resize with IMAGEIN…** in the first Windows 11 menu for PNG and WebP. Both opened via Explorer. The taskbar showed the blue check, the title read IMAGEIN and the second launch restored Dark. Multi-monitor changes and a full reboot remain unverified.

## Earlier 0.3.0 recording

Windows x64 development build, 15 December 2026. SHA-256 of the 9,207,296-byte recorded executable is `177999ae8573dfde01b7316eb6e270189969d19bb86ca427c6237c1744e938de`. This is a local test report, not a binary release.

## 0.3.0 Explorer follow-up

The later desktop build has SHA-256 0587ed9f0af8795ae7093097e5557bd11bc56b03fa79e61f52316456d323b255. The current classic and modern commands both pass --portable --quick and a single file. Direct --quick also skips the tray. A user must update an existing classic copy to obtain the fix. Only the exact previous command for the same owned path is eligible for repair or removal. This follow-up passed 90 library, 7 desktop and 2 DLL tests, Clippy, a compiled DLL smoke check and an unsigned MakeAppx package comparison. The separate identity build differs from the ordinary desktop binary. The recording below predates the shell change.

## Tested in the actual editor

A single editor session at 125% display scale used a disposable 198,474-byte JPEG, 1,451 × 3,064 pixels. Each job started from the same source. The table records actual encoded lengths. The image is a local QA fixture and is excluded from the repository.

| Request | Bytes | Output dimensions | Check |
| --- | ---: | --- | --- |
| 50 KB Auto | 49,148 | 628 × 1,327 | WebP preview |
| 50 KB PNG at original dimensions | — | — | Refusal with a choice to allow resizing, raise the limit or try WebP |
| 50 KB PNG with smaller dimensions allowed | 47,775 | 272 × 574 | Reopened PNG, 64 colors |
| 35 KB JPEG Auto quality | 34,680 | 487 × 1,028 | Reopened JPEG |
| 35 KB JPEG Q90 | 34,756 | 239 × 504 | Verified preview and separate save during development |
| 2 KB JPEG | — | — | Regular search stopped, no automatic thumbnail |
| 2 KB JPEG after choosing a thumbnail | 1,990 | 95 × 200 | Reopened JPEG |
| No byte target, crop and transparent canvas | 300,188 | 512 × 512 | Reopened RGBA PNG, clear edge and opaque center |

The JPEG at Q90 retained about 24% of the pixels of the Auto quality result at 35 KB. Higher Q can force more aggressive resizing. In PNG the final compression is lossless for the samples it receives. Reducing the palette changes colors and resizing discards spatial detail. Both changes appear in the result. The ordinary search has a 256-pixel long-edge floor when the chosen bounds allow it. An explicit thumbnail sets smaller bounds and still needs a successful proof and a separate save. Verify the form permits those dimensions.

The crop test dragged two corners to select a 1,017 × 1,468 region starting at (222, 598). Apply remained disabled for a mismatched 512 × 512 canvas until the test explicitly selected transparent padding. The saved content occupied 355 × 512 pixels. The original SHA-256 was unchanged. Light and dark comparison, 100% view, panning, a blank draft, malformed limit, MB to KB preset switching and error recovery were inspected during development. Fixed a reverse-drag endpoint error caught by the selection tests.

## Engine and preview

- A blank draft opens a source preview with no export or save. Malformed input invalidates the proof. Once an edit is selected, a blank maximum requests a separate no-target mode. It preserves the requested geometry with no additional size search. Auto normally keeps the source format when compatible. For example, a transparent canvas on a JPEG can produce PNG. An explicit JPEG needs permission to flatten transparent pixels.
- In the evaluator, use `none` instead of a decimal KB value, for example `evaluate.exe out photo.jpg auto none --width=720`. Input remains limited to 64 MiB. An independent 128 MiB encoded-output guard also applies. Outputs above the input guard cannot be reopened as a new input. With a user limit, equality still fails.
- One worker per editor services decode, export, proof and viewport jobs. Pan changes supersede stale detail requests. Only visible detail surfaces are retained, up to 2.4 million pixels total. Compact mode and collapse release those buffers. A full source decode can still be required during a job.
- Release checks passed 89 library tests, 6 desktop tests and 2 Explorer DLL tests. The previous capped matrix reproduced 69 hashes and 11 expected refusals. Seven new uncapped exports reopened and source hashes were unchanged. The real DLL also passed an in-process smoke test.

## Measurements

These measurements are from the earlier 0.3.0 recording.

Working set figures below are per process. The recording used `--timings`, which bypasses startup and tray creation. Private memory and working set measure different things. The active peak is specific to this image.

| Test | Working set | Observation |
| --- | ---: | --- |
| Tray alone with simulated settings | 11.7 MiB | 2.0 MiB private. No measured CPU increment in 2 seconds |
| Visible Compact before editing | 25.1 MiB | 2.8 MiB private |
| Visible editor peak during the recording | 47.5 MiB | Includes PNG refusal, JPEG, crop, save and comparison |
| Dark 100% comparison | 31.4 MiB | 8.5 MiB private |
| Settled comparison in Fit | 29.7 MiB | 7.2 MiB private |

Two warm hidden Compact launches reached the controls marker in 33.5 and 30.6 ms from the launcher. Typing 50 KB took 478 and 444 ms to reach Ready, including debounce. These are separate from visible first paint. A cold machine launch was not measured. The visible recording measured 374 ms from clicking 50 KB to Ready. Capture overhead affects timing. The earlier question about system file picker memory versus dropping the same file remains open. No sustained leak conclusion was drawn.

## 0.3.0 Windows integration and limits

Normal launches default to a tray icon and per-user startup on first use. The sign-in command runs the tray alone. Windows chooses the icon location. Check the overflow arrow. The tray does not listen for hotkeys or retain editor pixels. Open editors and the tray exit independently. Use `--portable` for standalone sessions. See the [README](../README.md) for removal.

The real preview tray was started with `--tray-preview`. The native menu checkmark toggled on, off and on, then Exit tray terminated the process. Tests used in-memory preferences. Actual user startup persistence, sign-in, a live Explorer restart and tray positioning were not tested. Windows startup controls or organizational policy can override a Run entry.

The [modern extension](../explorer/README.md) uses a separate x64 COM DLL. The DLL tests covered command title, icon location, eligible filesystem selections and the arguments to the adjacent editor. [Unsigned staging](../modern/README.md) checked matching identities, resources, four image extensions, logos and exported functions. The modern menu needs trusted package deployment. This 0.3.0 pass did not cover live installation. The 0.3.1 checks above covered the installed menu separately. The classic option remains separate. No certificate, machine settings or live Explorer registration were changed.

Other remaining checks include multi-monitor DPI changes, assistive technology, the system picker comparison, and large inputs beyond this desktop sample. Recoverable replacement remains engine-only. The desktop creates new files or reuses the original.
