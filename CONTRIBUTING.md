# Contributing to IMAGEIN

Anyone can propose a change. Open an issue for a bug or a design idea, or fork the repository and submit a pull request against main. For a large change, describe the intended user workflow first so we can agree on scope.

## Reproduce a problem

Include the Windows version, display scale, build or commit, input format and dimensions, selected settings, expected result and what happened. Use the fictional pass in docs or an image you can safely share. Remove personal files, paths, GPS and other sensitive metadata from examples and screenshots.

## Check your change

Follow the [Windows setup](README.md#try-the-engine). Run these checks from the project root after fetching dependencies.

```powershell
cargo fmt --check
cargo test --release --locked --offline --lib --bin IMAGEIN
cargo clippy --release --locked --offline --lib --bin IMAGEIN --examples --all-features -- -D warnings
cargo build --release --locked --offline --bin IMAGEIN --examples
```

For image-processing changes include an automated regression test and compare the decoded file, dimensions and byte count at the same ceiling. Check that the original hash stays unchanged. For desktop changes include keyboard steps, display scale and screenshots using fictional data. Use the simulated registry fixtures for Explorer tests. Keep generated files, private images and recordings out of commits.

Keep each pull request focused. Explain what you tested and any remaining limitations. Include attribution for dependencies and assets. Contributions are accepted under the [MIT License](LICENSE).
