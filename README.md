# TexCraft Studio

TexCraft Studio is a local LaTeX editor for desktop computers. The first release will let you open a folder, edit a document, compile its main file, and fix errors from the PDF preview or build log without losing your place.

**Project language** — Always use US English (`en-US`) for all project content and communication. The [language policy](AGENTS.md#required-language) applies to contributors and AI agents, including when a request arrives in another language.

**Current status · H1.2** — Open a local LaTeX document, follow its outline, edit with syntax highlighting, search and replace, undo, and save. TexCraft Studio checks for conflicting changes on disk and warns before closing an unsaved document. Multi-file projects come next in H1.3. Compilation and PDF preview are planned for H2.

![TexCraft Studio on Windows showing the outline and LaTeX source of Circle Geometry](docs/editor.png)

See the [interface guide](docs/interface.md) for keyboard controls, desktop checks, and the planned split view.

## Get started

On Windows, install stable Rust with the MSVC toolchain, Microsoft C++ Build Tools, WebView2, and Node.js with npm. See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). Development was tested with Node.js 26. Start at the repository root.

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

Press `Ctrl+O` to select an existing UTF-8 file or choose **Open example** to try a small document. The example is created once in the app's local data folder. Saving it preserves your edits between sessions. Editing works offline without a TeX installation or an account.

To build the standalone Windows executable, run `npm run tauri -- build --no-bundle` in `apps/desktop`. Launch `target/release/texcraft-desktop.exe` from the repository root. This development milestone does not include an installer.

## Run the checks

Stop the development server before running the browser tests. In `apps/desktop`, run `npm run build` for strict TypeScript and Svelte checks plus the frontend build. Run `npm test` with Google Chrome installed. The Playwright suite uses a simulated native bridge. Verify the [native picker and close behavior](docs/interface.md#desktop-check) separately in the executable.

Run the Rust checks from the repository root with Rustfmt and Clippy installed.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The first workspace build fetches the locked Rust dependencies, including the desktop host. For the libraries alone, run `cargo test --locked -p texcraft-core -p texcraft-io`. See the [document API and file policy](docs/architecture.md#opening-and-saving-documents) for details.

The quick test run lists two LaTeX integration tests as `ignored`. With LaTeX, latexmk, and Perl available, run them separately.

```sh
cargo test --locked --test latexmk -- --ignored --test-threads=1
```

If MiKTeX cannot find Perl on Windows, see the [environment checks](docs/latex.md). Tests use copies of the project fixtures under `target/texcraft-tests/`.

## Project guides

| Task | Guide |
| --- | --- |
| Choose the next task and check its acceptance criteria | [Roadmap](docs/roadmap.md) |
| Understand how Rust, Tauri, Svelte, and local processes work together | [Architecture](docs/architecture.md) |
| Design the editor, PDF viewer, and error states | [Interface](docs/interface.md) |
| Work with engines, references, security, and integration tests | [LaTeX builds](docs/latex.md) |
| Work with Codex and project skills | [Agent instructions](AGENTS.md) |

## Next task for an AI agent

Start a Codex session at the repository root. Name a skill explicitly or let Codex select one for the task. If the session was open when the skills were created, reopen it to refresh the catalog.

> Use $texcraft-ui and $texcraft-rust to implement H1.3 from docs/roadmap.md. Select a project folder and main file, open a chapter, and switch tabs while preserving edits, undo history, and the main file selection. Reuse the existing save safeguards. Report what you verified in the desktop webview.

For the H2 build process, combine `$texcraft-latex` and `$texcraft-rust`.
