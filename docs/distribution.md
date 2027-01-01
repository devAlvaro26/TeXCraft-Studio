# Distribute TeXCraft Studio on Windows

TeXCraft Studio ships as a [Tauri NSIS installer](https://v2.tauri.app/distribute/windows-installer/) for Windows x64. Setup installs the app for the current Windows account. It downloads WebView2 if the runtime is missing. Users can edit offline after installation. To compile documents, they also need [MiKTeX, pdfLaTeX, latexmk, and Perl](latex.md).

## Build locally

Use Windows x64 with [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/), stable Rust for `x86_64-pc-windows-msvc`, and x64 Node.js 26. Start in the repository root in PowerShell.

```powershell
cd apps/desktop
npm ci
npm run build:installer
```

The first build needs internet access to download dependencies and Tauri's packaging tools. The [build script](../apps/desktop/scripts/build-installer.mjs) checks the frontend, bundles it with the Rust application, and creates two files under `target/release-assets/` at the repository root. For version `0.1.0`, share both files.

- `TeXCraft-Studio_0.1.0_x64-setup.exe` installs the application.
- `TeXCraft-Studio_0.1.0_x64-setup.exe.sha256` contains the SHA-256 checksum of that installer.

To check a download, open PowerShell in the folder containing both files. Adjust the version as needed.

```powershell
$file = 'TeXCraft-Studio_0.1.0_x64-setup.exe'
$expected = (Get-Content -LiteralPath "$file.sha256" -Raw).Split(' ')[0]
(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $expected
```

A result of `True` means the file matches the checksum. The installer is **unsigned**. A checksum cannot identify the publisher. Windows may warn users or block the installer. Plan for [Windows code signing](https://v2.tauri.app/distribute/sign/windows/) before broad distribution.

## Publish from a Git tag

Commit the workflow, build script, and desktop configuration together. Push that commit to GitHub with Actions enabled. Tag the exact commit you want to distribute. For example, from the repository root on `main`, use a new version number.

```sh
git push origin main
git tag -a v0.2.0 -m "TeXCraft Studio 0.2.0"
git push origin refs/tags/v0.2.0
```

Follow **Actions → Release Windows installer**. After both jobs succeed, open **Releases → TeXCraft Studio v0.2.0** and download the installer and checksum from **Assets**.

- Every new tag triggers the [release workflow](../.github/workflows/release.yml), including names such as `preview/winter`. Branch pushes and tag deletions do not publish anything. Push one tag at a time. [GitHub skips tag push events for more than three tags in one push](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push).
- Tags such as `v0.2.0` and `0.2.0` set the Windows application and installer version for that build. Use three decimal components from 0 through 65535 without leading zeros. Other tags, including `v0.2.0-beta.1` and `v1.0.0-alpha`, keep the version in [tauri.conf.json](../apps/desktop/src-tauri/tauri.conf.json). The release always uses the original tag, and tags containing a hyphen are published as GitHub pre-releases. Choose a new numeric version for each upgrade.
- The Windows job runs Rustfmt, Clippy, workspace tests, Chrome tests, and the installer build. It installs the package silently on the disposable runner and verifies that the installed executable matches the release build (allowing Tauri's NSIS bundle-type marker patch). The separate publishing job verifies the checksum and [creates a release with generated notes](https://cli.github.com/manual/gh_release_create).
- Only the publishing job has `contents: write`. It uses GitHub's [built-in token](https://docs.github.com/en/actions/tutorials/authenticate-with-github_token). Keep tag creation restricted to trusted maintainers. If publishing fails with a permission error, check repository and organization Actions policies.

A failed build stops publication. Retry a transient failure from **Actions**. If the code needs a fix or a release already exists, use a fresh tag. The workflow never replaces a published installer.

## Permissions and security review

- **Tauri capabilities** ([main.json](../apps/desktop/src-tauri/capabilities/main.json)): The single `main` window grants only `core:event:allow-listen`, `core:event:allow-unlisten`, and `core:window:allow-destroy`. No webview filesystem, shell, dialog, HTTP, or opener scopes are enabled. The unit test `desktop_permissions_and_csp_remain_minimal` enforces this boundary.
- **Content Security Policy and window defaults** ([tauri.conf.json](../apps/desktop/src-tauri/tauri.conf.json)): `default-src 'self'; connect-src 'self' ipc: http://ipc.localhost; img-src 'self' data:; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'`, with `dragDropEnabled: false` and no `unsafe-eval`.
- **Rust-owned trust boundaries**: The webview passes only opaque document, project, build, or 64-character SHA-256 recovery IDs—never arbitrary filesystem paths. Native file dialogs run in Rust, symlinks and Windows reparse points are rejected, crash-recovery drafts live strictly under `app_local_data_dir()/recovery/`, and TeX builds or TexLab never start until the user explicitly confirms trust for the current session.

## License review

TeXCraft Studio is licensed under the **GNU General Public License, version 3** (`GPL-3.0-only`, see [LICENSE](../LICENSE)). The **About TeXCraft Studio** dialog in the toolbar displays the version, GPL-3.0 notice, absence-of-warranty disclaimer, and a summary of bundled open-source components.

Audited dependency inventory from locked manifests:

- **Rust workspace (`x86_64-pc-windows-msvc`, 246 crates in `Cargo.lock`)**: Zero unknown licenses. All crates use GPL-3.0-compatible licenses (`MIT`, `Apache-2.0`, `BSD-3-Clause`, `0BSD`, `Zlib`, `Unlicense`, `CC0-1.0`, `Unicode-3.0`, and five transitive `MPL-2.0` crates: `cssparser`, `cssparser-macros`, `dtoa-short`, `option-ext`, and `selectors`).
- **Frontend runtime (`apps/desktop/package-lock.json`, 48 non-dev packages)**: `MIT` (43), `Apache-2.0` (3, including `pdfjs-dist`), `Apache-2.0 OR MIT` (1), and `ISC` (1, `@lucide/svelte`). Dev-only test/build packages additionally include `BSD-3-Clause` and `MPL-2.0` tools not bundled into the desktop executable.
- **External local tools** (installed separately by the user): MiKTeX or TeX Live, `latexmk`, Perl, SyncTeX, and optional TexLab are never bundled into the installer.

Reproduce both offline license checks from the repository root:

```powershell
cargo metadata --filter-platform x86_64-pc-windows-msvc --format-version 1 --locked --offline
```

## Before broad distribution

### Clean Windows desktop checklist

Test the downloaded installer on a clean Windows x64 desktop (without an existing TeX installation first):

1. Run `TeXCraft-Studio_<version>_x64-setup.exe` after verifying its `.sha256` checksum and confirm per-user installation succeeds.
2. Launch TeXCraft Studio offline, open a disposable `.tex` file, edit, and save.
3. Make an unsaved edit, wait two seconds for the recovery backup, terminate the process unexpectedly, relaunch, and verify the **Recover unsaved changes** dialog restores the edit without overwriting the file on disk.
4. Click **Compile** without TeX installed and confirm setup guidance and **Retry** appear.
5. Install MiKTeX or TeX Live, restart, compile a project with pdfLaTeX/XeLaTeX/LuaLaTeX, and verify preview and SyncTeX navigation.
6. Test upgrading from an older version and uninstalling from Windows Settings.

### Additional platform validation gate

Windows x64 is currently the only announced desktop distribution. Before announcing Linux or macOS support, validate each target OS natively:

- Build and run `cargo test --workspace --locked`, including Unix file permissions, symlink rejection (`crates/texcraft-io/tests/files.rs`), and Unix process-group cancellation (`process-wrap`).
- Run the local TeX integration suite against native TeX Live across pdfLaTeX, XeLaTeX, and LuaLaTeX.
- Verify WebKitGTK (Linux) or WKWebView (macOS) rendering, PDF.js worker loading, native file dialogs, crash recovery, keyboard shortcuts, and packaging on a clean system.
