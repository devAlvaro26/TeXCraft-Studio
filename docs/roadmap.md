# Milestones and feature coverage

TeXCraft Studio implements the H0–H5 desktop workflow for existing LaTeX projects. The primary environment is Windows x64 with WebView2 and MiKTeX. The table separates delivered behavior from validation that requires a particular distribution or operating system.

## Acceptance criteria

| Milestone | Behavior to verify | Evidence and limits |
| --- | --- | --- |
| H0 · Rust foundation | Select an engine, generate distribution-specific arguments, and parse file and line diagnostics without starting a desktop app. | [Core tests and fixtures](../crates/texcraft-core/tests) cover three engines and both distribution profiles. |
| H1.1 · File safety | Preserve UTF-8, BOM, and line endings. Detect external changes and keep the original intact on failed writes. | [File tests](../crates/texcraft-io/tests/files.rs) cover revisions, Unicode paths, and replacement failures. Platform-specific tests run on their respective systems. |
| H1.2 · Desktop editor | Open a document, edit, undo, save, reopen, and confirm closing with unsaved changes. | [Standalone check](interface.md#standalone-document-check) and [browser suite](../apps/desktop/tests/desktop.spec.ts) cover cancellation, delayed saves, and conflicts. |
| H1.3 · Projects | Select a main document and switch chapters without losing edits, selection, scroll position, or history. | [Project check](interface.md#project-check) and [session tests](../apps/desktop/src-tauri/src/session.rs) cover multi-tab saves and replacement. |
| H2.1 · Local compilation | Ask for trust, check dependencies, save, compile in the background, and support cancellation. | [Build tests](../apps/desktop/src-tauri/src/build/tests.rs) include tool detection, stale revisions, failure, and cancellation. |
| H2.2 · PDF and diagnostics | Jump to an error in a chapter, repair it, and keep the previous PDF and zoom while rebuilding. | [Preview check](interface.md#preview-check) and browser tests cover PDF.js rendering, export controls, and stale responses. |
| H3 · Navigation | Navigate between source and PDF at different scales and rotations. Complete labels and open definitions across tabs. | [Navigation tests](../apps/desktop/src-tauri/src/session/navigation/tests.rs) cover SyncTeX and optional TexLab. See the verification record below. |
| H4.1 · Bibliographies | Resolve BibTeX and Biber citations, report a missing key, and clear the warning after editing the database. | [Citation fixtures](../crates/texcraft-core/tests/fixtures/citations) and [bibliography check](interface.md#bibliography-check). |
| H4.2 · Figures and indexes | Embed a figure from an included chapter, resolve index pages, and report rejected entries. | [Illustrated report](../crates/texcraft-core/tests/fixtures/illustrated) and [desktop check](interface.md#illustrated-report-check). |
| H4.3 · Engines and fonts | Switch among pdfLaTeX, XeLaTeX, and LuaLaTeX. Validate fonts and missing dependencies on MiKTeX and TeX Live. | [Font fixtures](../crates/texcraft-core/tests/fixtures/fonts) passed on MiKTeX. TeX Live has unit coverage only. |
| H4.4 · Incremental builds | Reuse unchanged output, detect changed dependencies, and preserve the prior PDF and SyncTeX map on failure. | [Cache tests](../apps/desktop/src-tauri/src/build/tests.rs) cover same-size edits with restored timestamps, changed images, and invalid metadata. See [cache limits](latex.md#incremental-builds). |
| H5 · Recovery and distribution | Restore unsaved files without writing to originals, review permissions and notices, and verify Windows installation, upgrades, and removal. | Recovery, permission checks, version reporting, and local packaging are covered. The [clean Windows lifecycle](distribution.md#clean-windows-desktop-checklist) remains unverified. |

## Verification record

The January 2, 2027 review used Windows x64, MiKTeX 26.5, and latexmk 4.90.

- The Rust workspace passed formatting, Clippy, and 63 default tests including documentation tests. The default run excludes 16 environment-dependent cases.
- All eight core TeX fixtures passed under each of the three engines, for 24 runs. Seven desktop integration tests passed with installed TeX tools, including the SyncTeX round trip, cancellation, and cache invalidation.
- The frontend built with zero Svelte errors or warnings. All 30 [browser tests](../apps/desktop/tests/desktop.spec.ts) passed in Chrome with a simulated native bridge. Its scenarios include project recovery, conflict handling, keyboard navigation, narrow layouts, PDF rotation, and late responses.
- A release build with an isolated application ID and version ran in WebView2. An interrupted session restored an unsaved example, undo and redo preserved the text, and discarding left the file unchanged. The example compiled twice with pdfLaTeX and once each with XeLaTeX and LuaLaTeX. The PDF rendered after each build.
- The earlier [Windows navigation check](interface.md#navigation-check) used TexLab 5.26.0 to complete `sec:data` and open its definition in an included chapter. TexLab was absent from PATH for this review, so the real language server test was skipped.
- The Windows x64 NSIS installer for `0.1.0` built locally and matched its generated checksum. All five [binary verifier tests](../apps/desktop/scripts/verify-installed-binary.test.mjs) passed. This run did not install, upgrade, or uninstall the application. Native Linux and macOS builds are unverified.

## End-to-end project check

1. Copy the [reference project](../crates/texcraft-core/tests/fixtures/references) to a disposable folder. Choose **Open folder**, select `main.tex`, and open `parts/data.tex`.
2. Edit the chapter, switch tabs, and verify independent undo histories. Compile from the chapter. Confirm that the PDF shows the edit and the reference to Section 1.
3. Add `\TeXCraftUndefined` on line 2 of the chapter and compile again. The last PDF should remain readable with a **Previous PDF** label. Select the diagnostic and check the file and line.
4. Undo the error and compile again. Confirm the preview updates and retains the zoom. Edit during another build and cancel it. The new edit should remain unsaved.
5. Follow the [crash recovery check](interface.md#crash-recovery-check) with the disposable copy. Verify that restoration does not grant permission to compile or start TexLab.

## Scope relative to TeXstudio

The original product goal uses TeXstudio as a feature reference and Overleaf as a visual reference. The current application covers the workflows above. Full [TeXstudio feature parity](https://texstudio-org.github.io/editing.html) extends beyond these milestones.

| Area | Available | Outside the implemented scope |
| --- | --- | --- |
| Editing | Existing files, undo and redo, highlighting, bracket matching, find and replace, line wrapping, and recovery | General New and Save As commands, snippets, macros, configurable key bindings, and spell checking |
| Structure | Project tree, tabs, document and bibliography outlines, main selection, and label navigation | Project-wide search and replace, bookmarks, and label refactoring |
| Scientific writing | Citation warnings, bibliographies, figures, indexes, and font diagnostics | Symbol palettes, table and equation wizards, and a template library |
| PDF | Split view, selection, zoom, rotation, page controls, export, and SyncTeX | PDF text search and a detached viewer |
| Compilation | Manual builds, three engines, incremental reuse, diagnostics, and logs | Build on save, arbitrary build recipes, and dedicated glossary controls |
