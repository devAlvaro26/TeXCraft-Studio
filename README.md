# TeXCraft Studio

TeXCraft Studio is a local LaTeX editor for desktop computers. Open a folder, edit a chapter, compile the main document, and check the PDF alongside your source.

**Project language** — Always use US English (`en-US`) for all project content and communication. The [language policy](AGENTS.md#required-language) applies to contributors and AI agents, including when a request arrives in another language.

**Current status · H5** — Crash recovery preserves unsaved project and standalone edits under local app data without modifying user files, **About TeXCraft Studio** displays GPL-3.0 and third-party license notices, minimal Tauri capabilities/CSP are guard-tested, and the Windows x64 NSIS installer packages with a verified SHA-256 checksum.

![TeXCraft Studio on Windows showing the circle geometry chapter beside its compiled PDF](docs/navigation.png)

See the [interface guide](docs/interface.md) for keyboard controls, desktop checks, and split view.

## Install on Windows x64

Open the repository's **Releases** page, download the file ending in `_x64-setup.exe`, and run it to install TeXCraft Studio for your Windows account. The installer is unsigned and Windows may show a security warning. If WebView2 is missing, setup needs internet access to install it. See [Compile a document](#compile-a-document) for the separate LaTeX tools.

## Get started

On Windows, install stable Rust with the MSVC toolchain, Microsoft C++ Build Tools, WebView2, and Node.js with npm. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Development was tested with Node.js 26. Start at the repository root.

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

Choose **Open folder** (`Ctrl+Shift+O`), select a **Main document**, and open other files from the sidebar. Use `Ctrl+Page Up` and `Ctrl+Page Down` to switch tabs. Save one file with `Ctrl+S` or all modified files with `Ctrl+Shift+S`. The folder and main selection last until you close or replace the project.

To edit one existing UTF-8 document, choose **Open file** (`Ctrl+O`). This replaces the current workspace. **Open example** creates an editable document once in the app's local data folder. Unsaved edits are backed up automatically under local app data so you can restore them after a crash without modifying your original files. Editing works offline without a TeX installation or an account. Open the info button in the toolbar to view **About TeXCraft Studio** and license notices.

Run `npm run build:installer` in `apps/desktop` to create the Windows x64 installer and its SHA-256 checksum in `target/release-assets/` at the repository root. To build just the executable, run `npm run tauri -- build --no-bundle` and launch `target/release/texcraft-desktop.exe`. See [Windows distribution](docs/distribution.md) for tag-based GitHub Releases.

## Compile a document

Install MiKTeX or TeX Live with the LaTeX engine your document uses (`pdflatex`, `xelatex`, or `lualatex`), `latexmk`, and Perl (required on PATH for MiKTeX). See the [tool checks and setup guide](docs/latex.md). Select the **LaTeX engine** beside **Compile** (defaults to **pdfLaTeX**) and choose **Compile** (`Ctrl+Enter`) from any tab to build the main document. Standalone `.tex` and `.ltx` documents also work. Only approve projects you trust. Local TeX tools can read and write files on your computer.

After confirmation, TeXCraft Studio saves modified files, checks for conflicts, and starts the build. Keep editing or choose **Cancel**. Changing the engine keeps your trust decision for the open workspace and leaves the current PDF and SyncTeX map paired until you rebuild; closing or replacing the workspace restores **pdfLaTeX**. The first successful build opens a split view when space allows. Use **Editor**, **Split**, or **PDF** in the status bar to switch views. The preview remembers the page, zoom, and scroll position across builds.

Choose an underlined error to jump to the reported line, even in a closed chapter. Use **Build log** for the tool output. **Previous PDF** marks a preview that may be out of date. **Export PDF** saves the last successful result to a new filename. Export before closing the project, replacing it, or changing the main document. The app keeps build output temporarily.

For bibliographies, install the [tools your document uses](docs/latex.md#bibliographies). Open the folder, select the main document, and edit the `.bib` file from the sidebar. Press `Ctrl+Enter` in that tab to save and rebuild. Try the [citation project](crates/texcraft-core/tests/fixtures/citations) with `main.tex` for BibTeX or `biber.tex` for Biber. The build summary shows the first unresolved key from the final LaTeX pass.

Try the [illustrated report](crates/texcraft-core/tests/fixtures/illustrated) with `main.tex` selected. Compile from `chapters/signal.tex` and check the plot on page 2 and the index on page 3. See [Figures and indexes](docs/latex.md#figures-and-indexes) for the required tools and file layout.

Try the [fonts project](crates/texcraft-core/tests/fixtures/fonts) with `pdflatex.tex` under **pdfLaTeX** or `unicode.tex` under **XeLaTeX** or **LuaLaTeX**. See [Build profiles and fonts](docs/latex.md#build-profiles-and-fonts) for engine-specific font setup and missing-dependency diagnostics.

## Navigate a project

- **Source to PDF** — After a successful build, place the cursor on a line and press `Ctrl+J` or choose **Show in PDF**. The preview highlights the matching position. Recompile after editing to refresh the map.
- **PDF to source** — Hold `Ctrl` and click a point on the page. With the preview focused, `Ctrl+J` returns to the highlighted position or uses the center of the view. The mapping follows zoom and rotation. These features require `synctex` on PATH.
- **Label tools** — Install [TexLab](https://github.com/latex-lsp/texlab/releases) separately and add its folder to PATH. Restart TeXCraft Studio. Inside `\ref{}`, press `Ctrl+Space` and select a suggestion with the arrow keys and `Enter`. Press `F12` on a reference to open its definition. The **Label tools** button offers both actions. Only trust projects you are comfortable opening with a local language server.

See the [navigation check](docs/interface.md#navigation-check) for a two-page example.

## Run the checks

Stop the development server before running the browser tests. In `apps/desktop`, run `npm run build` for strict TypeScript and Svelte checks plus the frontend build. Run `npm test` with Google Chrome installed. The Playwright suite uses a simulated native bridge. Verify the [native picker and close behavior](docs/interface.md#desktop-check) separately in the executable.

Run the Rust checks from the repository root with Rustfmt and Clippy installed.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The first workspace build fetches the locked Rust dependencies, including the desktop host. For the libraries alone, run `cargo test --locked -p texcraft-core -p texcraft-io`. See the [document API and file policy](docs/architecture.md#opening-and-saving-documents) for details.

The quick run skips sixteen integration tests. The full run uses MiKTeX or TeX Live (pdfLaTeX, XeLaTeX, and LuaLaTeX), latexmk, Perl, BibTeX, Biber, biblatex, MakeIndex, graphicx, makeidx, lmodern, fontspec, pdftotext, pdfimages, pdffonts, SyncTeX, and TexLab. If TexLab is unavailable, append `--skip texlab_completes` to the second command.

```sh
cargo test --locked --test latexmk -- --ignored --test-threads=1
cargo test --locked -p texcraft-desktop -- --ignored --test-threads=1
```

If MiKTeX cannot find Perl on Windows, see the [environment checks](docs/latex.md). Tests use copies of the project fixtures under `target/texcraft-tests/`.

## Project guides

| Task | Guide |
| --- | --- |
| Choose the next task and check its acceptance criteria | [Roadmap](docs/roadmap.md) |
| Understand how Rust, Tauri, Svelte, and local processes work together | [Architecture](docs/architecture.md) |
| Design the editor, PDF viewer, and error states | [Interface](docs/interface.md) |
| Work with engines, references, security, and integration tests | [LaTeX builds](docs/latex.md) |
| Create a Windows installer or publish a tagged release | [Windows distribution](docs/distribution.md) |
| Work with Codex and project skills | [Agent instructions](AGENTS.md) |

## Next task for an AI agent

Start a Codex session at the repository root. Name a skill explicitly or let Codex select one for the task. If the session was open when the skills were created, reopen it to refresh the catalog.

> Use $texcraft-latex, $texcraft-rust, and $texcraft-ui to complete post-H5 validation from docs/distribution.md and docs/roadmap.md: run the clean Windows installer/upgrade/uninstall check, run the live TeX Live integration matrix, or validate Linux or macOS natively before announcing support for additional platforms.
