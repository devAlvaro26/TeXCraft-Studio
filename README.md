# TexCraft Studio

TexCraft Studio is a local LaTeX editor for desktop computers. The first release will let you open a folder, edit a document, compile its main file, and fix errors from the PDF preview or build log without losing your place.

**Project language** — Always use US English (`en-US`) for all project content and communication. The [language policy](AGENTS.md#required-language) applies to contributors and AI agents, including when a request arrives in another language.

**Current status · H0** — The repository contains a Rust library, integration tests with real LaTeX documents, and guides for AI-assisted development. The Tauri window and the build service for user projects are planned. There is no desktop app to launch with `cargo run` yet.

![Workspace mockup with a file tree, source editor, and PDF preview](docs/workspace.svg)

*This design mockup uses [TeXstudio](https://texstudio-org.github.io/getting_started.html) as a feature reference and draws on [Overleaf](https://docs.overleaf.com/navigating-in-the-editor/working-with-the-pdf-viewer/editor-and-pdf-layout-and-sizing) for the panel layout.*

## Get started

Use a stable Rust toolchain that supports the 2024 edition, with Rustfmt and Clippy installed. Run these commands from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

The core works without Node.js, a network connection, or a TeX distribution. The quick test run lists two integration tests as `ignored`. With LaTeX, latexmk, and Perl available, run them separately.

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

## First task for an AI agent

Start a Codex session at the repository root. Name a skill explicitly or let Codex select one for the task. If the session was open when the skills were created, reopen it to refresh the catalog.

> Use $texcraft-rust to implement H1.1 from docs/roadmap.md. Start with tests for opening and saving files. Preserve line endings and check for conflicts with external changes. Keep the desktop window and compilation out of scope. When finished, list the files changed, tests run, and any limitations.

Use `$texcraft-ui` for H1.2. For the H2 build process, combine `$texcraft-latex` and `$texcraft-rust`.
