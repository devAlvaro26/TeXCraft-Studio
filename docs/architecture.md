# TeXCraft Studio architecture

## Design

TeXCraft Studio is a local desktop application with a Rust core and a Svelte frontend using strict TypeScript. [Tauri 2](https://v2.tauri.app/concept/architecture/) connects the system webview to Rust. Windows x64 with WebView2 and MiKTeX is the primary validation environment.

The editor **coordinates existing LaTeX tools**. This lets us focus on protecting documents, producing correct PDFs, and navigating to errors. Maintaining a custom TeX engine would also require compatibility work for document classes, fonts, packages, and bibliographies.

| Component | Responsibility | What to watch for |
| --- | --- | --- |
| Rust and Cargo | Project rules, typed options, diagnostics, and coordination | Keep the logic testable without opening a window |
| Tauri 2 | Native file dialogs, permissions, processes, and messaging | Webview differences and local resource access |
| Svelte, TypeScript, and Vite | Panels, keyboard commands, preferences, and visible state | Avoid copying the document on every keystroke |
| [CodeMirror 6](https://codemirror.net/docs/extensions/) | Editing, history, selection, and extensions | Verify LaTeX highlighting with nested environments and math |
| [PDF.js](https://mozilla.github.io/pdf.js/examples/) | Rendering and text selection in the preview | Bundle the worker locally, cancel stale tasks, and limit pages in memory |
| [latexmk](https://ctan.org/pkg/latexmk) and a local TeX distribution | Choose build passes, run the engine, and resolve dependencies | Detect missing Perl installations, engines, fonts, and packages |
| [TexLab](https://github.com/latex-lsp/texlab) through LSP | Reference completion and definition jumps | Send current buffers on demand and reject obsolete replies |

## Repository layout

The [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) contains two Rust libraries and the desktop host. The Svelte app has a separate npm lockfile.

```text
TeXCraft-Studio/
├── CONTRIBUTING.md                 development setup and verification
├── AGENTS.md                       repository instructions
├── .agents/skills/                 Rust, UI, and LaTeX workflows
├── .github/workflows/release.yml   checks and publishes tagged Windows builds
├── Cargo.toml and Cargo.lock       workspace and reproducible dependency resolution
├── crates/texcraft-core/           platform-independent rules
│   ├── src/document.rs             text format and edit revisions
│   ├── src/latexmk.rs              options by distribution and engine
│   ├── src/incremental.rs          .fdb_latexmk dependency parsing, invalidation, and SHA-256
│   ├── src/diagnostics.rs          file, line, and message records
│   ├── src/synctex.rs              PDF point and source location parsing
│   └── tests/                      document tests and opt-in TeX fixtures
├── crates/texcraft-io/             file access and save coordination
│   ├── src/lib.rs                  DocumentFile, save jobs, and receipts
│   ├── src/disk.rs                 conflict checks and file replacement
│   ├── src/error.rs                recoverable file errors
│   └── tests/files.rs              temporary-file integration tests
├── docs/                           decisions, milestones, and design
└── apps/desktop/
    ├── package.json and package-lock.json
    ├── scripts/                    installer build and installed binary verification
    ├── src/App.svelte              window, dialogs, and save coordination
    ├── src/lib/                    CodeMirror tabs, PDF preview, project files, and typed bridge
    ├── tests/                      Playwright workflows with simulated IPC
    └── src-tauri/                  Rust host, project catalog, session, and permissions
        ├── src/main.rs             command handlers and window lifecycle
        ├── src/project.rs          project scan and path checks
        ├── src/session.rs          documents, revisions, restore, and build requests
        ├── src/recovery.rs         atomic crash-recovery backups in app local data
        ├── src/build/              tool checks, process supervision, SyncTeX, and PDF export
        └── src/session/            workspace navigation and TexLab requests
```

### Desktop dependencies

- Tauri, its CLI, and `tauri-build` create the native window and embed the Vite output. The Tauri JS API sends commands and receives close events. Serde serializes typed replies and errors. Rust uses `tauri-plugin-dialog` for the file picker and `tempfile` for the first copy of the bundled example.
- Svelte 5 renders the interface with Lucide icons. TypeScript, `svelte-check`, Vite, and its Svelte plugin provide strict checks, development reloads, and production assets.
- `pdfjs-dist` supplies the PDF.js renderer, selectable text layer, and worker. Vite bundles the worker locally and loads the renderer on the first preview request. The app supplies PDF bytes directly. It does not activate PDF annotations, links, or scripts.
- CodeMirror's state, view, commands, language, and search packages manage the text, history, navigation, and find panel. The `stex` mode from `@codemirror/legacy-modes` and Lezer highlight tags color LaTeX syntax. The lightweight outline recognizes single-line chapter and section headings in LaTeX and entry headers in `.bib` files. It does not expand macros, interpret TeX environments, or validate bibliography syntax.
- `@codemirror/autocomplete` loads on the first successful label completion request. It presents suggestions, handles keyboard selection, and inserts the chosen label through an undoable transaction.
- The Rust host uses `serde_json` for bounded JSON-RPC messages over local pipes and `url` to convert between native paths and LSP file URIs. Both were already in the Cargo lockfile as transitive dependencies.
- Playwright Test runs the [browser workflows](../apps/desktop/tests/desktop.spec.ts) in Chrome. The mock replaces the native IPC boundary only. The [desktop check](interface.md#desktop-check) exercises the actual executable.
- [process-wrap](https://docs.rs/process-wrap/) groups each command with its descendants for cancellation and cleanup. The Windows host uses a [Job Object](https://learn.microsoft.com/en-us/windows/win32/procthread/job-objects), hidden console windows, and termination on drop. The Unix process group implementation still needs testing.

## Opening and saving documents

The [core document](../crates/texcraft-core/src/document.rs) accepts UTF-8 with or without a byte order mark (BOM). The editor receives LF separators, including any final newline. The original BOM and LF or CRLF style are restored on export. Files without separators default to LF for new lines. Deliberately adding or removing a final newline is an edit. Invalid UTF-8, null bytes, standalone carriage returns, and mixed separators cause an error before any write.

Each [file adapter](../crates/texcraft-io/src/lib.rs) manages one existing document. Use `DocumentFile::open`, read `document().text()`, submit edited text with `set_text`, and call `save` for synchronous use. Local revisions start at zero and advance only for distinct, valid edits. The disk version separately records the last confirmed revision, file identity, and exact bytes.

The adapter exposes three steps for callers that manage asynchronous writes directly.

1. Call `prepare_save` on the session to capture the text and revision. Only one save may be pending per session.
2. Move the job to a blocking I/O worker and call `write`. Editing may continue. A failed write or a dropped, unstarted job frees the save slot.
3. Return a successful receipt to `finish_save` on the originating session, even if the buffer changed. Acknowledging revision 7 leaves revision 8 dirty.

The desktop host uses `DocumentFile::save_text` on a blocking worker. This commits a CodeMirror snapshot and restores the previous Rust buffer on error. Recovery and build checks therefore keep the last acknowledged base revision after a failed write. The UI compares the current buffer with the successful snapshot and schedules another backup for edits made during the write. Undoing back to the saved text clears the unsaved indicator.

### File policy and limits

- The adapter resolves the parent directory at open time and accepts regular files only. It rejects final-component symbolic links, Windows reparse points, alternate data streams, and files with multiple hard links. Replacing a hard-linked file would break the link relationship. The Windows-only [winapi-util](https://docs.rs/winapi-util/latest/winapi_util/file/fn.information.html) dependency provides file identity and link count through a safe Rust API.
- Unchanged saves verify the file without replacing it. Changed saves require write access to the original and permission to create a sibling file. A read-only file can be opened. Keep edits pending if permissions prevent saving.
- The [tempfile](https://docs.rs/tempfile/latest/tempfile/struct.NamedTempFile.html#method.persist) dependency creates a unique sibling file and cleans it up on normal failure paths. The adapter writes and syncs the staged bytes, rechecks file identity and contents, then replaces the target in one rename operation. Missing files, replacements, and different bytes produce a conflict. The original is never opened with truncation.
- Windows excludes competing writers during staging and releases the handle just before replacement. Unix uses an advisory lock and copies the original read, write, and execute bits. The final check and rename are separate operations. A competing writer can still race them. Use trusted local directories. The adapter does not provide hostile-path isolation or guarantee directory durability after power loss.
- Replacement creates a new file identity. Custom access control lists, ownership, alternate streams, extended attributes, and other special metadata may change or be lost. Files requiring those properties need additional platform support before in-place editing.

## Multi-file projects

Rust keeps a [catalog](../apps/desktop/src-tauri/src/project.rs) for the folder chosen in the native picker. Opening a folder scans names once and lists `.tex`, `.ltx`, `.bib`, `.sty`, and `.cls` files, ignoring case. The scan skips dot-prefixed directories, symbolic links, and Windows reparse points. It stops with an error after 50,000 directory entries to bound the work of indexing a large folder. Opening an empty, unreadable, or oversized folder leaves the current workspace intact.

The catalog keeps native paths. The UI receives display names and uses array indices scoped to the current project ID. The host checks parent directories again during open, reload, and save. Each open file has its own document ID and disk version. The main selection refers to a catalog entry, so it remains valid when the tab closes or reloads. The folder and main selection live in memory until the project closes. Opening a project never starts a TeX process.

Each [document tab](../apps/desktop/src/lib/tab.svelte.ts) keeps a mounted CodeMirror view. Only the selected panel is visible. This preserves selection, history, and scrolling at the cost of retaining editor state for every open tab. Closing a tab destroys its view. Save all captures every requested snapshot before the first write, then writes in tab order. On failure it stops, selects the failed tab, and cancels any pending close. Earlier successful writes remain on disk. A canceled or failed replacement leaves all tabs mounted, even after choosing Discard all.

## State ownership

| Data | Owner | Invariant |
| --- | --- | --- |
| Edited text, selection, and history | CodeMirror state per document | Switching tabs or showing the PDF preserves undo history and cursor position |
| Open file and version on disk | Rust | A save acknowledgment for revision 7 never marks revision 8 as saved |
| Folder, main document, and trust decision | Rust project session | Editing a chapter leaves the build root unchanged |
| Builds and artifacts | Rust build coordinator | Only the current job can publish its PDF, map, and diagnostics |
| Panels, zoom, and theme | Svelte | View preferences never modify LaTeX sources |

Keep documents in their original folders. The window persists its theme in webview local storage. The release executable works without a database, server, or account.

## Local builds and PDF preview

The [build controller](../apps/desktop/src/lib/build.svelte.ts) handles one explicit request at a time and defaults to `pdfLaTeX`. It asks for trust on first use and saves pending edits before sending the workspace ID, main selection, typed engine choice (`pdflatex`, `xelatex`, or `lualatex`), and all open document ID and revision pairs. The [session](../apps/desktop/src-tauri/src/session.rs) validates that set, rechecks file identity and bytes, and resolves the main document. Standalone files use their parent folder. A failed check stops the build and can identify the tab that needs attention. Changing the selected engine keeps workspace trust intact and preserves the paired PDF and SyncTeX output until the next build. Closing or replacing the workspace resets both trust and the default engine.

The [Rust coordinator](../apps/desktop/src-tauri/src/build/mod.rs) allocates a unique job ID. A blocking worker runs the probes and latexmk without holding the session lock. A [Tauri channel](https://v2.tauri.app/develop/calling-rust/) delivers the job ID and progress. The command promise resolves with the final result. Each channel ignores late progress once its request finishes. Cancel targets an individual job. Closing or replacing a workspace waits for cancellation before releasing it.

The UI marks the result as older if editing continues. The host keeps attempt logs, a mutable build cache, and the published PDF and SyncTeX snapshot in separate temporary directories outside the project. Only a successful build replaces the published snapshot. A failed or canceled compile discards its mutable cache. A preflight error can retain the untouched cache. Changing the main document clears the old output, and changing workspaces resets trust.

Cache reuse requires a matching root, main document, engine, and distribution. The host reads a complete UTF-8 `.fdb_latexmk` up to 8 MiB and tracks project-local dependencies. It fingerprints regular files up to 64 MiB by content and larger files by length and modification time. See [incremental builds](latex.md#incremental-builds) for invalidation and limitations.

The [preview](../apps/desktop/src/lib/PdfPreview.svelte) requests the retained PDF by ID, keeps the displayed document until its replacement loads, and ignores late replies. Each [page renderer](../apps/desktop/src/lib/pdf.ts) owns its canvas and text layer. Only visible and nearby pages mount. Leaving that range or changing the scale cancels the rendering task. Page dimensions start with an estimate from the first sheet and update as pages load.

Rust matches [diagnostic paths](../apps/desktop/src-tauri/src/build/diagnostic.rs) to catalog entries without opening paths from logs. Paths are relative to the main document's directory or absolute under the workspace root. Only a matching catalog index or the current standalone file can be a navigation target. The UI opens closed files through the usual project command, checks the one-based line against the current CodeMirror buffer, and changes only the selection and scroll position.

```mermaid
sequenceDiagram
    participant UI as Svelte and CodeMirror
    participant Host as Tauri and Rust
    participant TeX as latexmk and engine
    participant PDF as PDF.js
    UI->>Host: Save modified revisions
    Host-->>UI: Confirm saved revisions or report a conflict
    UI->>Host: Build the project at the confirmed revision
    Host->>Host: Check trust, root document, and profile
    Host->>TeX: Start a job with its own ID
    TeX-->>Host: Return log and exit code
    alt Current job succeeded and PDF is readable
        Host-->>UI: Send PDF ID
        UI->>Host: Request preview by PDF ID
        Host-->>UI: Return PDF bytes
        UI->>PDF: Load the new version and preserve position
    else Error or cancellation
        Host-->>UI: Send job status and diagnostics
        UI->>PDF: Keep the last valid version
    end
```

During an active build, **Cancel** replaces **Compile** and additional compile shortcuts are ignored. The editor remains usable. A canceled or failed attempt cannot replace the last successful PDF.

## Crash recovery

Each tab sends a snapshot 1.2 seconds after typing pauses. A pending save or workspace change defers the timer. Blocking workers serialize file operations, and Rust ignores a snapshot whose saved revision has already been superseded. The host stages a versioned JSON file under `app_local_data_dir()/recovery/`, syncs it, and publishes it atomically. The filename is a hash of the original path. The file contains readable source text, the original path, optional project root, and a hash of the saved text. The 16 MiB limit applies to the encoded entry. A failed backup leaves the previous copy intact.

A new tab cannot overwrite an unclaimed backup. Saving, reloading, or closing a tab removes only a backup it created or restored. Returning to the saved text also clears that backup. On startup the host lists up to 128 valid drafts, prunes redundant copies, and checks for external edits or inaccessible originals. It checks the ID against the stored path and rejects redirected original folders during restore.

Restoration starts from an empty workspace. The host prepares a separate session and installs it only when every requested file opens. Restored tabs apply their drafts as undoable edits. No source file is written and no trust is granted. A changed disk version blocks automatic and group saves until the user resolves the conflict in that tab. A failed restore leaves the backups available for individual export to new filenames.

## Source navigation

The [navigation coordinator](../apps/desktop/src-tauri/src/session/navigation.rs) accepts a workspace ID and one typed operation. It checks document IDs or the current PDF ID before launching local tools on a worker. A new request supersedes the last one. Closing, saving, reloading, changing the main file, or starting a build cancels pending work. The UI also checks the active tab, cursor, buffer snapshots, and pending dialogs before applying a result.

- **SyncTeX** uses the retained successful output directory and its matching `.synctex.gz` file. The [core parser](../crates/texcraft-core/src/synctex.rs) selects one complete hit. [Coordinate conversion](../apps/desktop/src/lib/coordinates.ts) maps between unrotated PDF points measured from the top left and CSS pixels at the current scale and rotation. The device pixel ratio affects only the canvas backing store. Source lines and PDF pages start at 1.
- **TexLab** runs on demand. The [client](../apps/desktop/src-tauri/src/session/navigation/texlab.rs) starts a local process for each request, opens a snapshot of every tab, asks for completions or a definition, and sends shutdown and exit messages. It never sends save or build commands. Each process sees fresh document versions. This favors a simple lifetime over warm indexing for large projects. Each response is limited to 8 MiB. Server-initiated requests are declined.
- **Positions** in the desktop bridge use one-based lines and zero-based UTF-16 offsets within a line. LSP lines start at zero. Rust checks UTF-16 boundaries without indexing UTF-8 bytes. CodeMirror uses UTF-16 offsets in normalized text. The status bar displays columns starting at 1. SyncTeX jumps use the beginning of the line.
- **Targets** from both tools use the same catalog matching rules as diagnostics. Only local file URIs can become TexLab definition targets. Completion accepts plain label strings only. Opening a project starts no tools. The first label action requires workspace trust or confirmation in the label dialog. Label approval alone never authorizes a build.

## Desktop API

The [TypeScript bridge](../apps/desktop/src/lib/desktop.ts) calls [Rust commands](../apps/desktop/src-tauri/src/main.rs) backed by one [session](../apps/desktop/src-tauri/src/session.rs). The main window has event subscription and window destruction permissions. The webview cannot select an arbitrary path through IPC.

| Command | Contract |
| --- | --- |
| `app_version()` | Read the running Tauri package version, including a release build override. |
| `open_project(current)` | Pick a folder and return `{ id, name, files }`. Each source has a relative display `path` and `mainEligible` flag. Canceling returns `null`. |
| `open_project_file(projectId, entry)` | Require a valid catalog index. The UI selects an existing tab directly and the host rejects duplicate opens. |
| `set_main_document(projectId, id)` | Require an open `.tex` or `.ltx` document from this project. Return the confirmed catalog index. |
| `close_project(projectId)` | Release the folder, main selection, and all open files. |
| `open_document(current)` | Pick a standalone document. Canceling returns `null`. |
| `open_example()` | With no workspace open, create or reopen `Circle Geometry.tex` in the local app data directory. Never overwrite an existing example on open. |
| `save_document(id, revision, text)` | Require an open document ID and its last acknowledged revision. Rust checks the disk version and returns the saved revision. |
| `reload_document(id)` | Reopen the current path with a fresh ID after the user confirms discarding edits. |
| `close_document(id)` | Release one file after handling pending edits and remove its recovery draft. |
| `save_recovery_draft(id, revision, text)` | Persist an atomic crash-recovery backup for an open dirty document under `app_local_data_dir()/recovery/`. Ignore stale revisions and clear the tab's own draft when the text matches its saved base. |
| `list_recovery_drafts()` | Return pending recovery summaries with opaque 64-character SHA-256 IDs, project grouping keys, and `diskChanged` / `missing` flags. Prune backups that already match disk. |
| `restore_recovery(current, ids)` | Require an empty workspace and return `{ project, documents }` with recovered text applied as unsaved edits without modifying disk files or granting workspace trust. |
| `discard_recovery(ids)` | Delete the named recovery backups without touching any user files on disk. |
| `export_recovery_draft(id)` | Prompt for a new filename and write the recovered draft via `persist_noclobber`, refusing to overwrite an existing file. Canceling returns false. |
| `start_build(workspace, main, engine, revisions, trust, progress)` | Check the selected target, typed engine (`pdflatex`, `xelatex`, or `lualatex`), and saved revisions. Accept explicit trust for this session. Detect MiKTeX or TeX Live from the selected engine, send `{ buildId, phase }` while running, then return `{ status, engine, distribution, incremental, passes, durationMs, message, log, pdfId, diagnostics, unresolvedCitation, rejectedIndexEntries }` (`durationMs` in milliseconds). |
| `cancel_build(buildId)` | Signal only the matching active job. Wait for the original build request to finish before starting another. |
| `navigate(workspace, request)` | A `forward` request takes `pdfId`, `documentId`, and `line`. A `reverse` request takes `pdfId`, `page`, `x`, and `y`. A `labels` request takes `documentId`, `action`, `line`, `character`, `buffers`, and `trust`. The response kind is `page`, `source`, or `labels`. |
| `read_preview(pdfId)` | Check the current successful output ID, reject links and invalid headers, and read up to 64 MiB without holding the session lock. Return a binary IPC response as an `ArrayBuffer`. Larger files can still be exported. |
| `export_pdf(pdfId)` | Prompt for a new PDF filename. Recheck the retained output ID, stage a copy, and refuse to replace an existing file. Canceling returns false. |

Each diagnostic contains `{ file, line, message, target }`. The file is untrusted display text. A target is `{ kind: "project", entry }`, `{ kind: "standalone" }`, or `null` for an unresolved path. Only the first two enable navigation.

On success, `unresolvedCitation` holds the first [recognized citation key](latex.md#bibliographies) from the final engine log or `null`. The worker also reads the [MakeIndex transcript](latex.md#figures-and-indexes) in the current output directory. It reports the rejected count as `rejectedIndexEntries`, defaulting to zero when the summary is unavailable. Failed and canceled builds clear both warning fields. The UI displays warnings as plain text and keeps the PDF and SyncTeX map current. Neither warning identifies a source location.

For replacement commands, `current` is the project ID, standalone document ID, or `null` at startup. Document replies contain `id`, `entry` (null for standalone files), `name`, display `path`, normalized `text`, `lineEnding`, `hasBom`, and `revision`. The host reports failures as `{ code, message, documentId? }`. The UI uses `conflict` to offer a confirmed reload. Replacing the workspace invalidates its IDs. Reloading a single document invalidates only that document's old ID.

## Trust boundaries

Configure [Tauri capabilities](https://v2.tauri.app/security/capabilities/) per window and validate every argument in Rust. Never give the webview unrestricted command execution or arbitrary file access. Check resolved paths, links, and destinations outside the project folder, including those from diagnostics and PDF links. Serve local resources and treat logs as plain text.

Authors must be able to inspect a project without compiling it or starting project tools. The user decides whether to trust a project. Store that choice outside the document. See the [LaTeX build guide](latex.md) for execution details.
