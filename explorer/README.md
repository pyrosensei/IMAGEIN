# IMAGEIN Explorer command

This optional x64 Rust COM server implements one Windows 11 **Resize with IMAGEIN…** command. The DLL exports `DllGetClassObject` and `DllCanUnloadNow`. The CLSID and canonical command ID are both `{0844BFA5-E5BF-4643-A2C6-D2AE89F219D2}`. Use the same ID in both the package’s COM server and file context menu declarations. See [Microsoft’s packaged desktop context menu guidance](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/integrate-packaged-app-with-file-explorer). Building the DLL alone does not register a menu item.

Place `imagein_explorer.dll` beside the trusted `IMAGEIN.exe` in the same package directory. Use a COM surrogate with apartment threading. The server resolves the app and its first icon from the DLL’s absolute path. On explicit invocation it passes `--portable --quick` and one absolute file path directly to the app. The command checks both selection count and shell attributes, and accepts only file-system items with a JPG, JPEG, PNG or WebP suffix. Actual byte validation belongs to the application. There is no image decoder, installer or listener in the DLL.

## Offline checks

Run from the IMAGEIN project root on Windows with the GNU x64 Rust toolchain described in the [main README](../README.md). The locked dependencies must be cached.

```powershell
cargo build --manifest-path explorer/Cargo.toml --target-dir target/explorer --release --locked --offline
cargo test --manifest-path explorer/Cargo.toml --target-dir target/explorer --release --locked --offline
cargo clippy --manifest-path explorer/Cargo.toml --target-dir target/explorer --release --locked --offline --all-targets -- -D warnings
python -B explorer/check_dll.py target/explorer/release/imagein_explorer.dll
```

The Rust tests exercise the COM class factory with real shell item arrays. A test-only capture replaces process creation and checks the exact argument list. The separate x64 Python check loads the actual release DLL, verifies its exports, selection, title, adjacent icon path and unload eligibility, and never calls Invoke. Neither check registers the server, installs a package or launches IMAGEIN. Testing the actual menu and click-through requires a separate installed-package test.
