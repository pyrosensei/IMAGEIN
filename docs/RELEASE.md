# Release preparation

Working name Fits, draft version 0.1.0. Local preview only. No repository, release or publication has been created on GitHub.

1. Confirm the owner, copyright holder, repository name, working name and license. Recommendation — MIT for a small desktop utility with straightforward reuse. Add the approved LICENSE and Cargo metadata before describing the code as open source.
2. Review the notices in THIRD-PARTY.txt against Cargo.lock and any toolchain redistribution requirements. The Windows Cargo tree includes build tools. Some crates ship only an SPDX declaration. Check their upstream notices, especially egui, profiling, gl_generator, khronos_api, clipboard-win and winapi target support. Review signing and accessibility before wider distribution.
3. Test on a clean Windows machine with a normal user account. Exercise Explorer drop, native Open and Save dialogs, path paste into a file picker, cancellation, duplicate names and long Unicode paths. Test a lower-powered GPU and actual high-DPI monitor changes. Never upload private documents during QA.
4. Run the locked test/build commands from README. Recreate notices with tools/credits.ps1. Package the normal release build with tools/package.ps1. Check the archive inventory and SHA-256 hashes. Keep the source archive independent of the parent folder, local toolchain and QA inputs.
5. With explicit approval only, publish a scoped repository, tag the reviewed source and attach the x64 ZIP, checksums and notes to a GitHub release. Until then keep all artifacts local.

## Draft notes

A portable utility to produce a verified JPEG under a user-supplied maximum. Inspect the actual encoded bytes alongside the original and reuse the saved file path. Still JPEG/PNG input only. No range validation, automatic cropping, HEIC support or guarantee of portal acceptance.
