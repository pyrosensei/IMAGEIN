# IMAGEIN release checklist

**Status on 15 December 2026** · [IMAGEIN 0.3.2](https://github.com/pyrosensei/IMAGEIN/releases/tag/v0.3.2) is a public GitHub release. Its binary includes preview releases in update checks. The pre-rename desktop package is archived separately. See [current desktop checks](DESKTOP.md). Check first-run startup, persistent opt-out, exit, sign-in, uninstall and Explorer restart in a disposable account before distribution. The original [design proposal](archive/FRONTEND.md) includes deferred work. The source repository is public. Confirm the taskbar icon and saved appearance from the deployed Windows 11 menu, including after relaunch.

## Release checks and distribution channels

Use semantic tags such as `v0.3.2`. Mark previews as GitHub prereleases. The default build includes published previews. Set `IMAGEIN_CHANNEL=stable` at build time to exclude both GitHub prereleases and prerelease version tags. Both channels ignore drafts, invalid tags, older versions and differences in build metadata alone. The preview build compares against its numeric Cargo version. Use a higher numeric version for the next stable release if preview users should receive a notice.

The checker makes one anonymous HTTPS GET to [the GitHub releases endpoint](https://docs.github.com/en/rest/releases/releases#list-releases) for pyrosensei/IMAGEIN and looks at the first 20 records. It ignores all response links, bodies and asset instructions. A notice opens the fixed project releases page only after a click. WinHTTP uses the system TLS checks, disables redirects, authentication and cookies, and limits reads to 512 KiB. The worker checks a five-second time budget between blocking calls and uses short per-operation timeouts. Offline, proxy-only, rate-limited and oversized responses may leave an older cached notice in place. A manual check reports failure. Automatic failures stay quiet. No polling occurs after startup.

The desktop and Explorer commands share a local cache. An exclusive file lock prevents simultaneous checks. Attempts are recorded before sending, including failures. Manual checks bypass the 24-hour cooldown. `--offline` blocks release network actions for that launch. Automated tests, QA and `--timings` runs bypass live requests. Test an actual new release and the browser link separately before relying on live delivery.

For the Microsoft Store prototype, build with `IMAGEIN_STORE=1` in a separate target folder. The build omits the GitHub transport and classic command registration code. It also skips tray startup and ignores tray-only launch modes. The Store manages updates. Use the package’s built-in Explorer extension. A local prototype does not establish Store listing, approval or delivery.

## Before creating a release candidate

1. Confirm the release comes from pyrosensei/IMAGEIN and includes the MIT license and applicable notices. Review name suitability before distribution.
2. Review the [locked third-party notices](../THIRD-PARTY.txt), Rust library notices and redistribution terms. Regenerate with `tools\credits.ps1` using the release toolchain. Keep privately licensed samples and parent research out of all packages.
3. Complete the [frontend acceptance checks](archive/FRONTEND.md#acceptance-checks). Use a clean standard-user Windows account, disposable files, screen reader, high contrast, two monitors and several display scales. Require separate authorization for live Explorer tests. Check both removal and upgrade. The old Fits verb must block enabling a duplicate.
4. Rebuild the locked default binary from the [README](../README.md), run format checks, tests, Clippy and the evaluator cases. Do not ship a `qa` build. Record the toolchain, OS, hashes, launch method, idle CPU and memory. Confirm real output paths and save failure recovery on disk.

## With separate packaging approval

Review `tools\package.ps1` before running it. It stages a new `dist\IMAGEIN-<version>` directory and refuses to reuse an existing one. Confirm the executable metadata, archive inventory, source build from the extracted tree, notice coverage and SHA-256 checksums. Ensure archived screenshots are clearly labeled. Include current screenshots of fictional data only after testing the actual window. Exclude toolchains, QA outputs, local paths and test inputs. Verify the clean install and removal flow. Signing requires separate approval.

Publish a tag, portable ZIP, source ZIP, checksums and release notes only after explicit owner approval. Describe the strict maximum, local processing, changes to metadata or color, limitations on source sizes and the lack of any guarantee that a form accepts the result.
