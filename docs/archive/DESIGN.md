# Choosing a one-photo workflow

> Historical notes for an earlier build. See the [current desktop guide](../DESKTOP.md) for the shipped workflow.

The [PowerToys request](https://github.com/microsoft/PowerToys/issues/8790) starts with a byte budget. The [UPSC FAQ, questions 43–45](https://upsconline.gov.in/OTRP/candidate/faq.php) illustrates why a green light must be qualified. That example specifies 20–300 KB, JPG/JPEG, pixel constraints and legibility. Always check the current form. 200 KB is our example.

## Visual study • 14 December 2026

- Opened the [Squoosh](https://squoosh.app/) device-screen demo. A divider with a large two-color handle makes inspection inviting. Its 100% control is easy to find, but the panels obscure some of the image and a quality slider requires guesswork. Keep proof controls outside the image. Give presets tactile, discrete stops and let the user type an exact ceiling.
- Inspected [ImageOptim's window](https://imageoptim.com/ImageOptim-app.png) and [workflow](https://imageoptim.com/mac). Its checkmarks and aligned file sizes take one glance. A table alone can't show if small print survived.
- Unexpected reference — [Panic Nova](https://nova.app/images/en/hero-14.png). The bright upper rim, quieter sidebar and deep editing field separate activity from content. Limit the optional wash to the surround and keep opaque controls. Glass could pick up distracting colors behind small text.
- The image search service was rate limited. Used the live demo and official product screenshots directly. No UI assets were copied.

## Three studies

Illustrative content and draft numbers for a fictional student pass. The actual app computes every result.

~~~text
A   Proof desk                                 light / cobalt
┌ Fits   + Open                              Appearance ┐
│ Campus pass.png • 1.7 MB                │ Maximum     │
│ ┌ Original ──────┬ Copy ──────────┐     │ [ 200   KB ]│
│ │ RIVER SCHOOL   │ RIVER SCHOOL   │     │ 50 100 200  │
│ │ Mira Sen       │ Mira Sen       │     │             │
│ │ Lab 07 • 08:30 │ Lab 07 • 08:30 │     │ ✓ Under cap │
│ └────────────────┴────────────────┘     │ 198,322 B   │
│  Compare    Fit  [100%]    Drag to pan  │ [Save copy] │
└───────────────────────────────────────────────────────┘
B   Quick slip                                  apricot / lilac
          ┌──────────────────────────────┐
          │ ▧ Campus pass.png    1.7 MB  │
          │ Make it under [200] KB       │
          │ ━━━━━━━━●━━━━━━━━━━━━━━━━━   │
          │ [ Inspect ]   [ Save 198 KB ]│
          └──────────────────────────────┘
C   Print counter                               ink / acid yellow
┌───────────────────────────────────────────────────────┐
│ 198 / 200 KB     ▰▰▰▰▰▰▰▰▰▱      [EXPORT JPEG ↗]    │
├───────────────────────────────────────────────────────┤
│                 RIVER SCHOOL                          │
│                 Mira Sen                              │
│                 Lab 07 • 08:30                        │
└ [hold for original] ─────────────────────────── [1:1] ┘
~~~

Choose A. Synchronized panning keeps a line under scrutiny while the limit and proof stay visible. B is quick but hides the proof, and C makes the byte ratio look like a score to maximize. A smaller file can be perfectly fine.

## Shipped choices

Use Segoe UI and Semibold with 14–16 point controls and 27 point entry and result figures in egui logical units. The window opens at 974 × 628, with 20 point margins, a 16 point gutter and 22 point settings padding. The outer focus ring is two points wide. The limit field changes its border and shows a caret. Named presets, status words and a drawn check mark keep meaning visible without color. There is no animation to turn off.

| Surface | Light | Dark |
|---|---|---|
| Surround | #F4F5F9 | #17181D |
| Panel | #FFFFFF | #24252C |
| Proof mat | #E9EAEE | #101115 |
| Text | #191A28 | #F6F6FA |
| Verified | #007359 | #62DFBB |

Iris #5041DA, Pine #006E62, Rose #B53852 and Lake #145DBB have lighter companions for text on dark backgrounds. Dawn runs clockwise from #E3DDFF to #FFDFCF, #FFECDB and #C0E6EC. The picture is always on a neutral mat.

## Implementation

Rust and eframe give one portable binary, with a graphics-driver and memory cost. The OpenGL renderer sleeps between events. A worker decodes the source, then another produces the proof. Editing cancels stale results, with a 140 ms delay only during typing. The engine tests actual JPEG lengths and searches for a higher fitting quality. If the quality floor fails, the square root of the byte ratio estimates the next long edge. Only the final measured length counts. This is a fast heuristic, with no claim of globally optimal quality. The saved file must match that exact byte buffer and decode correctly.

## Later

Minimum-size and pixel-range warnings, a lossless transparent PNG path, color-managed proofs, HEIC import, batch jobs and screen-reader testing. Keep one-copy verification first. No online service, file associations, shell extensions, tray or persistent preferences.
