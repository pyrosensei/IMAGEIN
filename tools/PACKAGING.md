# Building the Windows release

Use PowerShell 7 in the repository root. Follow the toolchain instructions in [README](../README.md). Fetch both locked Cargo graphs before working offline. The build scripts use the x64 GNU target and LLVM-MinGW. They remap local paths in Rust and native dependencies and check the resulting files for Windows user paths.

## GitHub download

Run `./tools/package.ps1` from a clean, committed checkout. It sets `IMAGEIN_CHANNEL=stable` for the public build so update checks skip prereleases. It tests and builds the Windows app. A fresh directory under `dist` contains the standalone EXE, Windows ZIP, source archive from the same revision, SHA-256 checksums and unpacked files. Review the ZIP contents and verify the checksums before sharing. The script never creates a tag or publishes a release.

## Full MSIX for Store testing

Use the Windows SDK version of MakeAppx.exe. The verified modern stage supplies the icons. The full package contains the editor and the Explorer DLL. Its build excludes the GitHub release client, skips tray startup and relies on the package for the Explorer command.

```powershell
$stage = ./modern/stage.ps1 | Select-Object -Last 1
$sdk = (Get-Command MakeAppx.exe).Source
./tools/store.ps1 -Stage $stage -MakeAppx $sdk -Prototype
```

The prototype uses a placeholder identity. The script runs MakeAppx validation, then compares each archived payload with the staged files. It leaves the unsigned MSIX in a fresh directory under `target`. Keep it out of public downloads.

For a Store submission, reserve the name in Partner Center. Replace `-Prototype` with `-IdentityName`, `-Publisher` and `-PublisherDisplayName` using the exact values in Product identity. Check the reserved display name, icons, version, full-trust justification and applicable Store requirements. Test the complete package in a clean Windows account. Local package validation does not establish certification. The script never signs, registers or submits an app.
