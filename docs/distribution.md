# Distribute TexCraft Studio on Windows

TexCraft Studio ships as a [Tauri NSIS installer](https://v2.tauri.app/distribute/windows-installer/) for Windows x64. Setup installs the app for the current Windows account. It downloads WebView2 if the runtime is missing. Users can edit offline after installation. To compile documents, they also need [MiKTeX, pdfLaTeX, latexmk, and Perl](latex.md).

## Build locally

Use Windows x64 with [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/), stable Rust for `x86_64-pc-windows-msvc`, and x64 Node.js 26. Start in the repository root in PowerShell.

```powershell
cd apps/desktop
npm ci
npm run build:installer
```

The first build needs internet access to download dependencies and Tauri's packaging tools. The [build script](../apps/desktop/scripts/build-installer.mjs) checks the frontend, bundles it with the Rust application, and creates two files under `target/release-assets/` at the repository root. For version `0.1.0`, share both files.

- `TexCraft-Studio_0.1.0_x64-setup.exe` installs the application.
- `TexCraft-Studio_0.1.0_x64-setup.exe.sha256` contains the SHA-256 checksum of that installer.

To check a download, open PowerShell in the folder containing both files. Adjust the version as needed.

```powershell
$file = 'TexCraft-Studio_0.1.0_x64-setup.exe'
$expected = (Get-Content -LiteralPath "$file.sha256" -Raw).Split(' ')[0]
(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $expected
```

A result of `True` means the file matches the checksum. The installer is **unsigned**. A checksum cannot identify the publisher. Windows may warn users or block the installer. Plan for [Windows code signing](https://v2.tauri.app/distribute/sign/windows/) before broad distribution.

## Publish from a Git tag

Commit the workflow, build script, and desktop configuration together. Push that commit to GitHub with Actions enabled. Tag the exact commit you want to distribute. For example, from the repository root on `main`, use a new version number.

```sh
git push origin main
git tag -a v0.2.0 -m "TexCraft Studio 0.2.0"
git push origin refs/tags/v0.2.0
```

Follow **Actions → Release Windows installer**. After both jobs succeed, open **Releases → TexCraft Studio v0.2.0** and download the installer and checksum from **Assets**.

- Every new tag triggers the [release workflow](../.github/workflows/release.yml), including names such as `preview/winter`. Branch pushes and tag deletions do not publish anything. Push one tag at a time. [GitHub skips tag push events for more than three tags in one push](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push).
- Tags such as `v0.2.0` and `0.2.0` set the Windows application and installer version for that build. Use three decimal components from 0 through 65535 without leading zeros. Other tags, including `v0.2.0-beta.1`, keep the version in [tauri.conf.json](../apps/desktop/src-tauri/tauri.conf.json). The release always uses the original tag. Choose a new numeric version for each upgrade.
- The Windows job runs Rustfmt, Clippy, workspace tests, Chrome tests, and the installer build. It installs the package silently on the disposable runner and compares the installed executable with the build. The separate publishing job verifies the checksum and [creates a release with generated notes](https://cli.github.com/manual/gh_release_create).
- Only the publishing job has `contents: write`. It uses GitHub's [built-in token](https://docs.github.com/en/actions/tutorials/authenticate-with-github_token). Keep tag creation restricted to trusted maintainers. If publishing fails with a permission error, check repository and organization Actions policies.

A failed build stops publication. Retry a transient failure from **Actions**. If the code needs a fix or a release already exists, use a fresh tag. The workflow never replaces a published installer.

## Before broad distribution

Test the downloaded installer on a clean Windows desktop. Confirm that the app launches, opens and saves a disposable document, reports missing TeX tools, and compiles after the tools are installed. Check upgrades from a previous version and uninstall from Windows Settings. The runner check covers the installed executable. These desktop and upgrade checks remain part of [H5](roadmap.md).
