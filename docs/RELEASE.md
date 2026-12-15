# IMAGEIN release checklist

**Status on 15 December 2026** · 0.3.1 desktop release candidate. The pre-rename desktop package is archived separately. See [current desktop checks](DESKTOP.md). Check first-run startup, persistent opt-out, exit, sign-in, uninstall and Explorer restart in a disposable account before distribution. The original [design proposal](FRONTEND.md) includes deferred work. The source repository is public. Confirm the taskbar icon and saved appearance from the deployed Windows 11 menu, including after relaunch.

## Before creating a release candidate

1. Confirm the release comes from pyrosensei/IMAGEIN and includes the MIT license and applicable notices. Review name suitability before distribution.
2. Review the [locked third-party notices](../THIRD-PARTY.txt), Rust library notices and redistribution terms. Regenerate with `tools\credits.ps1` using the release toolchain. Keep privately licensed samples and parent research out of all packages.
3. Complete the [frontend acceptance checks](FRONTEND.md#acceptance-checks). Use a clean standard-user Windows account, disposable files, screen reader, high contrast, two monitors and several display scales. Require separate authorization for live Explorer tests. Check both removal and upgrade. The old Fits verb must block enabling a duplicate.
4. Rebuild the locked default binary from the [README](../README.md), run format checks, tests, Clippy and the evaluator cases. Do not ship a `qa` build. Record the toolchain, OS, hashes, launch method, idle CPU and memory. Confirm real output paths and save failure recovery on disk.

## With separate packaging approval

Review `tools\package.ps1` before running it. It stages a new `dist\IMAGEIN-<version>` directory and refuses to reuse an existing one. Confirm the executable metadata, archive inventory, source build from the extracted tree, notice coverage and SHA-256 checksums. Ensure archived screenshots are clearly labeled. Include current screenshots of fictional data only after testing the actual window. Exclude toolchains, QA outputs, local paths and test inputs. Verify the clean install and removal flow. Signing requires separate approval.

Publish a tag, portable ZIP, source ZIP, checksums and release notes only after explicit owner approval. Describe the strict maximum, local processing, changes to metadata or color, limitations on source sizes and the lack of any guarantee that a form accepts the result.
