# Roadmap

**H2** completes the first end-to-end editing workflow on Windows. An author can keep a thesis open, edit a chapter, and rebuild the main document even after a compilation error. Each milestone has a testable outcome. Break larger milestones into smaller changes using H1.1 as a model.

| Milestone | Outcome | Acceptance criteria |
| --- | --- | --- |
| H0 · Complete | Rust foundation, build profiles, initial log parser, and project skills | The quick checks and both integration fixtures pass with MiKTeX using pdfLaTeX, XeLaTeX, and LuaLaTeX |
| H1.1 · Complete | Open and save a document in Rust | Editing preserves file format, detects external changes, and protects the original if a save fails |
| H1.2 · Complete | First Tauri window with Svelte and CodeMirror | Open a `.tex` file from a dialog, edit, undo, save, and reopen it. Warn before closing with unsaved changes |
| H1.3 · Complete | Projects with multiple source files | Select a folder and main file, open a chapter, and switch tabs without losing the selection or undo history |
| H2.1 · Complete | Local builds on demand | Detect MiKTeX, Perl, and latexmk. Explain how to fix missing dependencies. Run builds in the background and support cancellation |
| H2.2 · Complete | PDF preview and clickable diagnostics | Open a real PDF in PDF.js, introduce a chapter error, jump to the exact line, fix it, and preserve zoom across builds |
| H3 · Complete | SyncTeX navigation and editing assistance | Navigate in both directions with zoom and rotation. Complete a label and jump to its definition with TexLab |
| H4.1 · Complete | Bibliographies and citation warnings | Resolve citations with BibTeX and Biber, show an unresolved key, and refresh the preview after a bibliography edit |
| H4.2 · Complete | Illustrated documents and indexes | Build a project with an included chapter, an image, and a generated index. Verify the page references and keep generated files outside the source folder |
| H4.3 · Complete | Build profiles and fonts | Validate TeX Live alongside MiKTeX, select the engine, and test engine-specific fonts and missing dependencies |
| H4.4 · Complete | Incremental builds | Compare cold and warm builds, invalidate changed dependencies, and preserve the previous PDF and map on failure |
| H5 · Complete | Desktop distribution | Recover changes after a crash, review permissions and licenses, test installation on a clean Windows system, and validate each additional platform before announcing support |

## H1.1 in three small changes

The [document tests](../crates/texcraft-core/tests/document.rs) cover the format and edit counter. The [file tests](../crates/texcraft-io/tests/files.rs) cover saves, external changes, and recovery after failures. These passed on Windows. The Unix permissions and symlink test still needs a Unix runner.

1. **File format.** Read and write UTF-8 bytes with or without a BOM. Detect LF or CRLF and preserve the presence or absence of a final newline. Opening and saving without edits must produce identical bytes. For unsupported encodings or mixed line endings, preserve the original and report a clear error before rewriting anything.
2. **Revisions.** Track the editing revision separately from the version on disk. Start saving revision 7, edit revision 8 before the write completes, and verify that revision 8 remains unsaved. Also test a change made by another process.
3. **Writing to disk.** Use a temporary folder with spaces and accented characters in its name. Write a temporary file next to the original and replace the original safely on the target platform. Simulate permission and replacement failures. Verify that the original bytes survive and the user sees the error. Document how permissions and links are handled.

## H1.2 desktop verification

The [Windows desktop check](interface.md#desktop-check) passed with the release executable and a disposable copy of the bundled example. The [browser tests](../apps/desktop/tests/desktop.spec.ts) also cover delayed saves, rapid close requests, and failed file selection. Compare, Save As, and crash recovery remain future work.

## H1.3 acceptance scenario

The project workflow passed on Windows with a disposable folder. The [project checks](interface.md#project-check) cover both successful saves and conflicts in background tabs. Main document selection is per session. Reopening the folder refreshes the source list.

Use a copy of the [reference project](../crates/texcraft-core/tests/fixtures/references). Select its folder and choose `main.tex` as the main document. Open `parts/data.tex`, make an edit, and switch to `main.tex`. Return to the chapter, undo, redo, and save. Check the selection, scroll position, and independent undo history in both tabs. The main document must stay selected for future builds. Cancel a close with unsaved edits in both tabs and verify that neither buffer is lost.

## H2.1 desktop verification

The [Windows build check](interface.md#build-check) passed with MiKTeX 26.5, pdfLaTeX, and latexmk 4.90. The exported PDF included the edited chapter and a resolved reference to Section 1. A failure at line 2 left the previous PDF available. Canceling a live build preserved newer edits. The app also reported missing Perl in a separate process with a restricted PATH.

## H2.2 desktop verification

The [preview check](interface.md#preview-check) passed in the Windows release executable with WebView2 at 125% scaling, MiKTeX 26.5, pdfLaTeX, and latexmk 4.90. The locally bundled PDF.js worker rendered the edited formula and the reference to Section 1. Selecting the error in `parts/data.tex` focused line 2. After repair, the preview showed the new text at 72% zoom with both scroll positions preserved. Cancellation kept the last successful PDF readable. Locking the chapter blocked the save and preserved both the unsaved edit and the previous PDF. A separate launch without Perl showed setup guidance and a retry action.

The Chrome suite uses a real three-page PDF and simulated native commands. It checks page navigation at minimum zoom, keyboard resizing, narrow windows, delayed replies, failed preview loads, and reopening a closed chapter.

## H2 acceptance scenario

Work on a copy of the [reference fixture](../crates/texcraft-core/tests/fixtures/references/main.tex). Set `main.tex` as the root and open `parts/data.tex`. Edit the circle area formula, compile, and verify that the PDF shows the edit and the reference to Section 1. Add `\TeXCraftUndefined` on the second line of the included file and recompile.

The previous PDF should remain readable and display a “Previous PDF” label. Selecting the error should open line 2 of the included file. Fix the error, compile twice in quick succession, and check that only the latest revision appears.

Repeat with Perl unavailable, a locked file, and a cancellation during the build. The editor must preserve changes and remain responsive. Closing the project must leave no running processes or results that could appear in the next session.

## H3 navigation and editing assistance

The [navigation check](interface.md#navigation-check) passed in the Windows release executable with WebView2 at 125% scaling. TexLab 5.26.0 completed `sec:data` in an unsaved reference and opened the definition in the included chapter. With MiKTeX 26.5 and latexmk 4.90, SyncTeX matched chapter line 2 on page 2 at 72% zoom. Both the keyboard round trip and a reverse jump after clockwise rotation returned to the correct line.

The Chrome suite checks all four orientations, narrow layouts, and stale responses. The [native integration tests](../apps/desktop/src-tauri/src/session/navigation/tests.rs) also exercise missing maps, UTF-16 positions, and unsaved chapter labels. Continuous background indexing, general-purpose completions, and additional desktop platforms remain unverified or outside this milestone.

## H4.1 bibliographies

The [citation fixtures](../crates/texcraft-core/tests/fixtures/citations) passed with pdfLaTeX, XeLaTeX, and LuaLaTeX on Windows using MiKTeX 26.5 and latexmk 4.90. The core tests verify the rendered citation, final log, bibliography, auxiliary records, and SyncTeX map with BibTeX and Biber.

The [bibliography check](interface.md#bibliography-check) passed in the Windows release executable with WebView2 at 125% scaling and pdfLaTeX. Keyboard navigation selected the entry in the open database. Both backends produced a readable PDF with a warning for the missing key. Repairing the entry cleared the warning and restored the numeric citation without moving focus out of the editor.

## H4.2 illustrated documents and indexes

The [illustrated report](interface.md#illustrated-report-check) passed with MiKTeX 26.5, latexmk 4.90, and MakeIndex 2.18. The core tests confirmed the image and page references with pdfLaTeX, XeLaTeX, and LuaLaTeX. In the Windows release executable, pdfLaTeX produced a readable PDF when MakeIndex rejected an entry. Repairing the chapter restored the entry on page 3. A missing image opened line 7 and left the previous preview available. Generated files stayed outside the project. [Reverse navigation near the figure](interface.md#navigating-and-completing-references) can land on the image instead of the adjacent paragraph.

## H4.3 build profiles and fonts

Engine selection (`pdfLaTeX`, `XeLaTeX`, and `LuaLaTeX`, defaulting to `pdfLaTeX`) and distribution-aware profiles for MiKTeX and TeX Live passed the Rust unit tests, Chrome browser tests, and MiKTeX 26.5 integration tests (`MiKTeX-pdfTeX 4.27`, `MiKTeX-XeTeX 4.18`, `LuaHBTeX 1.25.7`, `latexmk 4.90`, `SyncTeX 1.5`). All seven core integration fixtures passed with pdfLaTeX, XeLaTeX, and LuaLaTeX, verifying Type 1 `lmodern` fonts under pdfLaTeX, OpenType `CID Type 0C` Latin Modern fonts under XeLaTeX and LuaLaTeX, SyncTeX output, and offline failures for missing packages, missing fonts, and `fontspec` under pdfLaTeX.

The desktop integration suite verified switching between pdfLaTeX, XeLaTeX, and LuaLaTeX while preserving workspace trust, refreshing PDF and SyncTeX pairing on each build, reporting clickable project diagnostics for missing fonts and packages, and keeping generated files outside the project folder. Unit tests validated TeX Live detection, command options, `max_print_line=4096` environment overrides, mixed-PATH companion tool resolution, and bundled-Perl fallback. Running the live TeX integration suite on an actual TeX Live installation and manually verifying the [fonts check](interface.md#build-profiles-and-fonts-check) in the Windows WebView2 executable remain pending.

## H4.4 incremental builds

Incremental builds reuse a temporary per-target cache directory outside the project folder keyed by workspace root, main document, engine, and TeX distribution, while publishing independent copies of the validated PDF and SyncTeX map into a separate immutable snapshot directory. Project-local dependencies recorded in `.fdb_latexmk` are fingerprinted with SHA-256 so same-second, same-size edits and deleted files invalidate only the affected dependency entries without modifying user sources. Changing the main document, engine, or distribution, or hitting a compile failure or cancellation, clears the cache while leaving the last published PDF and SyncTeX map untouched.

On Windows with MiKTeX 26.5 and `latexmk 4.90`, all 24 core integration tests passed across pdfLaTeX, XeLaTeX, and LuaLaTeX, and all 7 desktop TeX integration tests passed (`texlab_completes` skipped without TexLab on PATH). On the illustrated report with a local `.sty` package, a cold pdfLaTeX build ran in 2875 ms (3 rule passes), a warm unchanged build ran in 1569 ms (0 passes), a warm same-size/same-mtime chapter edit ran in 2099 ms (2 passes), a warm `.sty` edit ran in 2072 ms (1 pass), and a warm PNG replacement ran in 2099 ms (2 passes), while subsequent compile failures preserved both the previous PDF and its SyncTeX map byte-for-byte. Live TeX Live runs and native WebView2 desktop checks remain pending.

## H5 desktop distribution

Crash recovery stores atomic, revision-checked JSON backups of unsaved edits under `app_local_data_dir()/recovery/` (bounded to 16 MiB, rejecting symlinks/reparse points and never writing into user folders). Saving, reloading, or cleanly closing removes backups automatically. On startup, the **Recover unsaved changes** modal dialog restores multi-tab projects or standalone files as undoable unsaved edits without touching files on disk or granting build/TexLab trust, flags files modified externally on disk, and offers **Save copy** (`persist_noclobber`) or **Discard** for deleted originals.

The [permissions and license review](distribution.md#permissions-and-security-review) audited all 246 locked Windows Rust crates and 48 runtime npm packages under `GPL-3.0-only`, added the in-app **About TeXCraft Studio** legal notices dialog, and locked the minimal Tauri capabilities and CSP with the unit test `desktop_permissions_and_csp_remain_minimal`. All 60 Rust unit/doc tests, 30 Chrome Playwright tests, and the local Windows x64 NSIS installer build (`TeXCraft-Studio_0.1.0_x64-setup.exe`, 2.76 MiB, verified SHA-256 checksum) passed. Interactive testing on a clean Windows desktop (install, upgrade, uninstall, WebView2 crash recovery), live TeX Live integration runs, and native Linux/macOS validation remain pending before announcing additional platforms.

## Long-term feature coverage

Track [TeXstudio editing features](https://texstudio-org.github.io/editing.html) explicitly and test them through common writing tasks. Full feature parity extends beyond H2.

| Area | Initial features | Later additions |
| --- | --- | --- |
| Editing | Highlighting, search, replace, indentation, and undo | Multiple cursors, folding, snippets, customizable shortcuts, and macros |
| Structure | File tree and main document | Chapter outline, bookmarks, global search, and label refactoring |
| Scientific writing | Errors, references, and citations | Spell checking, symbols, table and equation wizards, and templates |
| PDF | Split view, page navigation, zoom, rotation, text selection, and SyncTeX | Search and a separate viewer window |
| Builds | Reproducible profile and build log | Build on save, advanced profiles, indexes, and glossaries |

## Working with AI

Assign one testable behavior per change. Specify the milestone, an example, what must stay intact, and how to verify the result. Review file changes, dependencies, permissions, persistent data, and tests before committing to Git. Request an independent review of file saves and process execution before distributing the app.

The [Windows release workflow](distribution.md) runs the Rust checks, frontend build, browser tests, and an installation check for pushed tags. H5 still includes testing on a clean Windows desktop, reviewing permissions and licenses, and validating additional platforms. Extend routine checks to pull requests and Linux. Run TeX integration tests separately for each distribution. Automate the native window check on a Windows desktop runner. Measure typing latency, viewer memory usage, and cold and warm build times with the same documents before choosing optimizations.
