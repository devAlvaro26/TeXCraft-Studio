# Contributing to TeXCraft Studio

Use **US English (`en-US`)** for all project work, including discussions, code, documentation, tests, UI text, diagnostics, and commits. Preserve user documents, proper names, external identifiers, and raw tool output. Test Unicode paths and source text.

## Report a problem

Include the operating system, the version shown in **About TeXCraft Studio**, reproduction steps, and the expected and actual results. For build issues, include the selected engine, distribution, `latexmk -norc -v` output, and a small example you can share. Remove personal paths, document content, and private bibliography data from reports and screenshots.

## Set up a checkout

Windows x64 is the validated development environment. Install [Tauri's Windows prerequisites](https://v2.tauri.app/start/prerequisites/), stable Rust with MSVC, Rustfmt, Clippy, Node.js with npm, and Google Chrome. The Windows build uses Node.js 26. The [LaTeX toolchain](docs/latex.md#desktop-setup) is optional for editing and the default test suites.

Start in the repository root. Use the checked-in lockfiles.

```sh
cd apps/desktop
npm ci
npm run tauri -- dev
```

This starts Vite and the native application. The browser alone cannot access local files. To test a release build, run `npm run tauri -- build --no-bundle` in `apps/desktop` and launch `target/release/texcraft-desktop.exe` from the repository root.

## Make a change

Read the [milestone criteria](docs/roadmap.md) and [architecture](docs/architecture.md). Work on one observable behavior at a time. For a bug, reproduce it with a failing test or documented desktop scenario before changing the implementation.

| Area | Where to work | What to preserve |
| --- | --- | --- |
| Document format and build policy | `crates/texcraft-core` | Deterministic behavior without Tauri, Node.js, or external processes. Keep engine options and log parsing here. |
| File I/O | `crates/texcraft-io` | Format, revisions, conflict detection, and the original bytes after a failed write. |
| Workspace, recovery, and tools | `apps/desktop/src-tauri` | Validate IDs, paths, revisions, and arguments in Rust. Keep blocking work off the UI thread. |
| Editor and preview | `apps/desktop/src` | Use strict TypeScript and the typed bridge. Preserve focus, keyboard access, undo history, and the last usable PDF. |
| Packaging | `apps/desktop/scripts` and `.github/workflows` | Keep installer versioning and verification consistent with the [distribution guide](docs/distribution.md). |

Use disposable copies of [fixtures](crates/texcraft-core/tests/fixtures) for builds, writes, crashes, and installer checks. Treat documents, configuration files, paths, and logs as untrusted input. Never send them to external services. Keep editing and compilation available offline without an account. Explain new dependencies and permission changes, update the relevant lockfiles, and document changed commands or contracts.

## Verify the change

Run the Rust checks from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For the libraries alone, run `cargo test --locked -p texcraft-core -p texcraft-io`. The default suite skips tests that need real TeX tools. For changes to builds, diagnostics, or navigation, follow the [Windows integration instructions](docs/latex.md#run-the-tests-on-windows). Record the distribution, engines, optional tools, and any skipped cases.

Stop the development server and run the frontend and packaging checks in `apps/desktop`.

```sh
npm run build
npm test
node --test scripts/verify-installed-binary.test.mjs
```

Playwright runs the real editor and PDF viewer in Chrome with simulated native commands. Also run the affected [desktop checks](docs/interface.md#desktop-check) in WebView2 with a disposable project. Check keyboard navigation, focus, both themes, and narrow layouts for visual changes. For packaging changes, follow the [installer checks](docs/distribution.md#build-locally) on an appropriate test machine.

## Submit a pull request

- Describe the user-visible change, how to reproduce it, and the relevant acceptance criteria. Link an issue when available.
- List the checks you ran, their results, and anything you could not verify. Include screenshots for visual changes using sample content.
- Review `git status --short` and `git diff --check`. Keep build artifacts, personal documents, and local configuration out of commits.
- Use concise, descriptive commits, for example `fix: preserve edits made while saving`. Update the guides with the implementation.
