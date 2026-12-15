# Windows 11 Explorer command staging

This opt-in local build prepares an **unsigned** x64 app and a sparse identity package source tree. It creates no package registration, default viewer, startup entry, certificate, classic menu verb or installed files. It never loads the DLL or starts IMAGEIN. The default portable build has no MSIX identity. The modern menu entry requires a separate signed deployment and a live Windows 11 test.

## Build and inspect

Use Windows x64, PowerShell 7, stable Rust for x86_64-pc-windows-gnu and LLVM-MinGW with windres on PATH. Run from the repository root. In the development checkout, `. .\local.ps1` selects the existing private toolchain. For a fresh checkout, populate both Cargo caches first with `cargo fetch --locked` and `cargo fetch --locked --manifest-path explorer/Cargo.toml`.

```powershell
$stage = .\modern\stage.ps1
.\modern\verify.ps1 -Stage $stage
Get-ChildItem -LiteralPath $stage -File -Recurse | Get-FileHash
```

Each run creates a fresh directory below `target/modern`. The script temporarily sets `IMAGEIN_MODERN=1` for a separate release build and restores the previous shell value. It also builds the command with `cargo build --manifest-path explorer/Cargo.toml --target-dir target/explorer --release --locked --offline`.

- **external** contains IMAGEIN.exe and imagein_explorer.dll side by side. Keep these together at the same external location. The command resolves its own adjacent EXE and passes a single selected file with `--quick`.
- **package** contains AppxManifest.xml and the three PNG logos. Each logo is rendered at its own dimensions from the original Rust icon geometry. Only this directory is the input for a future sparse package.
- **verify.ps1** reads the actual PE resources, compares the EXE identity with the XML, checks x64 and unsigned status, verifies the two COM exports, four supported extensions and shared class ID, and opens the three logos to check sizes and transparency. This is a structural check. It cannot prove Windows registration, Explorer visibility or successful invocation.

## Before any deployment

The package uses development identity `IMAGEIN.Desktop`, application ID `IMAGEIN` and placeholder publisher `CN=IMAGEIN Development`. For a release, confirm the package name and publisher, match both manifests to the chosen signing certificate, and update the four-part XML version alongside Cargo's version. Keep CLSID `{0844BFA5-E5BF-4643-A2C6-D2AE89F219D2}` aligned with the DLL. The package declares a COM surrogate and one Explorer verb for each of .jpg, .jpeg, .png and .webp. It does not claim a file association.

Separate approval is required for packaging, signing, installation or live testing. Before shipping, verify SDK packaging, certificate trust, external location registration, updates, removal, menu placement, single-file Unicode paths, unsupported selections and clean exit in a disposable Windows 11 profile. Check for existing classic entries before enabling another integration. The local staging process never manages a live installation.

References include Microsoft's [identity package with external location](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/grant-identity-to-nonpackaged-apps) and [Explorer command integration](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer).
