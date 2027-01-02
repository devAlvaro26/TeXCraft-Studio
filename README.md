# TeXCraft Studio

TeXCraft Studio is a local LaTeX editor for desktop computers. Open a folder, edit a chapter, compile the main document, and check the PDF alongside your source.

**Windows x64** is the current distribution target. The editor runs offline without an account. Compilation uses a separately installed LaTeX toolchain. The [milestone review](docs/roadmap.md) lists the implemented workflows, verification results, and remaining gaps in TeXstudio feature coverage.

![TeXCraft Studio on Windows showing the circle geometry chapter beside its compiled PDF](docs/navigation.png)

See the [interface guide](docs/interface.md) for keyboard controls, desktop checks, and split view.

## Install on Windows x64

Open the repository's **Releases** page, download the installer ending in `_x64-setup.exe` and its `.sha256` file, [check the download](docs/distribution.md#build-locally), and run the installer for your Windows account. The installer is unsigned, so Windows may show a security warning. If WebView2 is missing, setup needs internet access to install it. See [Compile a document](#compile-a-document) for the separate LaTeX tools.

## Run from source

On Windows, install stable Rust with the MSVC toolchain, Microsoft C++ Build Tools, WebView2, and Node.js with npm. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Development was tested with Node.js 26. Start at the repository root.

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

## Open and edit documents

Choose **Open folder** (`Ctrl+Shift+O`), select a **Main document**, and open other files from the sidebar. Use `Ctrl+Page Up` and `Ctrl+Page Down` to switch tabs. Save one file with `Ctrl+S` or all modified files with `Ctrl+Shift+S`. The folder and main selection last until you close or replace the project.

To edit one existing UTF-8 document, choose **Open file** (`Ctrl+O`). This replaces the current workspace. **Open example** creates an editable document once in the app's local data folder. Create new sources in your file manager before opening them. The editor preserves the UTF-8 byte order mark and LF or CRLF line endings. Choose **About TeXCraft Studio** in the toolbar to view the version and license notices.

### Recover edits after a crash

After 1.2 seconds without typing, the editor requests a local backup. Drafts contain plain text and original paths in the app's local data folder. Each encoded backup has a 16 MiB limit. Recent changes can be lost before a backup finishes. Save regularly.

On startup, choose **Restore** to reopen the edits without writing to disk. If the file changed on disk, review that tab before using **Save** or **Reload from disk**. **Save copy** exports a draft to a new file when the original is unavailable. **Discard** deletes the backup. Press `Esc` to decide later from the welcome screen.

## Compile a document

Install MiKTeX or TeX Live with the LaTeX engine your document uses (`pdflatex`, `xelatex`, or `lualatex`), `latexmk`, and a working Perl interpreter. See the [tool checks and setup guide](docs/latex.md). Select the **LaTeX engine** beside **Compile** (defaults to **pdfLaTeX**) and choose **Compile** (`Ctrl+Enter`) from any tab to build the main document. Standalone `.tex` and `.ltx` documents also work. Only approve projects you trust. Local TeX tools can read and write files on your computer.

After confirmation, TeXCraft Studio saves modified files, checks for conflicts, and starts the build. An unresolved recovery conflict stops automatic saves and compilation. Keep editing or choose **Cancel**. Changing the engine keeps your trust decision for the open workspace and leaves the current PDF and SyncTeX map paired until you rebuild. Closing or replacing the workspace restores **pdfLaTeX**. The first successful build opens a split view when space allows. Use **Editor**, **Split**, or **PDF** in the status bar to switch views. The preview remembers the page, zoom, and scroll position across builds.

Choose an underlined error to jump to the reported line, even in a closed chapter. Use **Build log** for the tool output. **Previous PDF** marks a preview that may be out of date. **Export PDF** saves the last successful result to a new filename. Export before closing the project, replacing it, or changing the main document. The app keeps build output temporarily.

For bibliographies, install the [tools your document uses](docs/latex.md#bibliographies). Open the folder, select the main document, and edit the `.bib` file from the sidebar. Press `Ctrl+Enter` in that tab to save and rebuild. Try the [citation project](crates/texcraft-core/tests/fixtures/citations) with `main.tex` for BibTeX or `biber.tex` for Biber. The build summary shows the first unresolved key from the final LaTeX pass.

Try the [illustrated report](crates/texcraft-core/tests/fixtures/illustrated) with `main.tex` selected. Compile from `chapters/signal.tex` and check the plot on page 2 and the index on page 3. See [Figures and indexes](docs/latex.md#figures-and-indexes) for the required tools and file layout.

Try the [fonts project](crates/texcraft-core/tests/fixtures/fonts) with `pdflatex.tex` under **pdfLaTeX** or `unicode.tex` under **XeLaTeX** or **LuaLaTeX**. See [Build profiles and fonts](docs/latex.md#build-profiles-and-fonts) for engine-specific font setup and missing-dependency diagnostics.

## Navigate a project

- **Source to PDF** — After a successful build, place the cursor on a line and press `Ctrl+J` or choose **Show in PDF**. The preview highlights the matching position. Recompile after editing to refresh the map.
- **PDF to source** — Hold `Ctrl` and click a point on the page. With the preview focused, `Ctrl+J` returns to the highlighted position or uses the center of the view. The mapping follows zoom and rotation. These features require `synctex` on PATH.
- **Label tools** — Install [TexLab](https://github.com/latex-lsp/texlab/releases) separately and add its folder to PATH. Restart TeXCraft Studio. Inside `\ref{}`, press `Ctrl+Space` and select a suggestion with the arrow keys and `Enter`. Press `F12` on a reference to open its definition. The **Label tools** button offers both actions. Only trust projects you are comfortable opening with a local language server.

See the [navigation check](docs/interface.md#navigation-check) for a two-page example.

## Project guides

| Topic | Guide |
| --- | --- |
| Feature coverage and test evidence | [Milestones](docs/roadmap.md) |
| Development setup, checks, and pull requests | [Contributing](CONTRIBUTING.md) |
| Rust libraries, Tauri commands, and data ownership | [Architecture](docs/architecture.md) |
| Keyboard controls, PDF preview, and desktop checks | [Interface](docs/interface.md) |
| Distributions, fonts, bibliographies, and troubleshooting | [Local LaTeX builds](docs/latex.md) |
| Installer, versioning, and releases | [Windows distribution](docs/distribution.md) |

Use US English (`en-US`) for project content and communication. Preserve user documents, proper names, and raw tool output.

## License

TeXCraft Studio is distributed under the [GNU General Public License, version 3](LICENSE) (`GPL-3.0-only`). **About TeXCraft Studio** shows the running version and component notices.
