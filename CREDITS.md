# Credits and distribution notes

Fits uses Rust, eframe and egui for its Windows interface, image for decoding, orientation and resampling, jpeg-encoder for JPEG output and rfd for Windows file dialogs. Cargo.lock pins the dependency graph. [THIRD-PARTY.txt](THIRD-PARTY.txt) lists the Windows build dependencies, their declared licenses, packaged notices and embedded font terms. The portable bundle also includes the Rust standard library's supplied notices.

The Windows installation supplies Segoe UI and Semibold at runtime. No Windows font files are distributed. The epaint fallback set includes Ubuntu Light, Hack, Noto Emoji and the emoji icon font. The check mark, print illustration, sample card and fictional signature were drawn for this project. The bars on the sample pass are decorative. No personal data or product reference assets are bundled.

The private test input [Couple of flower](https://commons.wikimedia.org/wiki/File:Couple_of_flower.jpg) by சசிகுமார் காமராஜ் is available under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Local QA rotated, scaled and compressed it. Neither the photo nor its derivatives are included in the source or portable archives.

The project owner and license are pending. The terms of the dependencies remain separate. The source archive includes a release checklist under docs.
