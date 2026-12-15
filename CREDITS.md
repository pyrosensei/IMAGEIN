# IMAGEIN credits and distribution notes

The [0.3 backend](docs/ENGINE-0.3.md) uses Rust, image, zune-jpeg, mozjpeg-rs, png, libwebp through libwebp-sys, fast_image_resize, quantette, sha2 and Windows APIs including WIC. The desktop release checker uses WinHTTP, semver and serde_json. Cargo.lock pins the dependency graph. [THIRD-PARTY.txt](THIRD-PARTY.txt) lists Windows build dependencies and their packaged notices, including libwebp. Regenerate it with `tools/credits.ps1` after a dependency change.

The separate 0.1 desktop preview uses eframe, egui, jpeg-encoder and rfd. Its archived notices cover the Rust standard library and that build's fonts and dependencies. Windows supplies Segoe UI and Semibold. No Windows font files are distributed. The check mark, print illustration, sample card and fictional signature were drawn for this project. The bars on the sample pass are decorative.

The private test input [Couple of flower](https://commons.wikimedia.org/wiki/File:Couple_of_flower.jpg) by சசிகுமார் காமராஜ் is available under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Local QA rotated, scaled and compressed it. Neither the photo nor its derivatives are included in the source or portable archives.

The backend checks also read [scikit-image example data](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.chelsea) and development images in local crate caches for webp and jpegli-rs. The private QA directory stays outside release archives. The comparison scripts use Pillow, NumPy and a separate fast-ssim2 executable. None runs in the IMAGEIN engine.

IMAGEIN is maintained by [pyrosensei](https://github.com/pyrosensei) under the [MIT License](LICENSE). The terms of the dependencies remain separate.
