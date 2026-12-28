# TexCraft Studio architecture

## Initial decisions

Build a local desktop app with a Rust core and a Svelte frontend using strict TypeScript. [Tauri 2](https://v2.tauri.app/concept/architecture/) connects the system webview to Rust. Windows with MiKTeX is the first validation platform. Design path handling, process management, and keyboard shortcuts so they can be tested on Linux and macOS later.

The editor **coordinates existing LaTeX tools**. This lets us focus on protecting documents, producing correct PDFs, and navigating to errors. Maintaining a custom TeX engine would also require compatibility work for document classes, fonts, packages, and bibliographies.

| Component | Responsibility | What to watch for |
| --- | --- | --- |
| Rust and Cargo | Project rules, typed options, diagnostics, and coordination | Keep the logic testable without opening a window |
| Tauri 2 | Native file dialogs, permissions, processes, and messaging | Webview differences and local resource access |
| Svelte, TypeScript, and Vite | Panels, keyboard commands, preferences, and visible state | Avoid copying the document on every keystroke |
| [CodeMirror 6](https://codemirror.net/docs/extensions/) | Editing, history, selection, and extensions | Verify LaTeX highlighting with nested environments and math |
| [PDF.js](https://mozilla.github.io/pdf.js/examples/) | Rendering, search, and text selection in the preview | Bundle the worker locally, cancel stale tasks, and limit pages in memory |
| [latexmk](https://ctan.org/pkg/latexmk) and a local TeX distribution | Choose build passes, run the engine, and resolve dependencies | Detect missing Perl installations, engines, fonts, and packages |
| [TexLab](https://github.com/latex-lsp/texlab) through LSP, planned | Completions, symbols, and semantic navigation | Synchronize revisions and avoid duplicate builds on save |

## Repository layout

Use one [Cargo workspace](https://doc.rust-lang.org/cargo/reference/workspaces.html) in a single repository. H0 contains one library. Create the planned directories when their first consumer needs them.

```text
TexCraft-Studio/
├── AGENTS.md                       shared instructions for agents
├── .agents/skills/                 Rust, UI, and LaTeX workflows
├── Cargo.toml and Cargo.lock       workspace and reproducible dependency resolution
├── crates/texcraft-core/           H0 · rules independent of the desktop window
│   ├── src/latexmk.rs              options by distribution and engine
│   ├── src/diagnostics.rs          file, line, and message records
│   └── tests/                      .tex fixtures and opt-in tests
├── docs/                           decisions, milestones, and design
└── apps/desktop/                   H1 · Svelte app with Vite
    ├── src/lib/                    editor, viewer, project, notifications, and bridge
    └── src-tauri/                  Rust host and window permissions
```

In H1.1, start with a `document` module in the core for file format and revision handling. Put disk operations in a Rust adapter that can be tested without a window. Add `crates/texcraft-io` as a library if this milestone includes disk I/O. In H1.2, add `apps/desktop/src-tauri` to the workspace and delegate to those libraries. Keep a single lockfile for the frontend once it exists.

## State ownership

| Data | Owner | Invariant |
| --- | --- | --- |
| Edited text, selection, and history | CodeMirror state per document | Switching tabs or showing the PDF preserves undo history and cursor position |
| Open file and version on disk | Rust | A save acknowledgment for revision 7 never marks revision 8 as saved |
| Folder, main document, and trust decision | Rust project session | Editing a chapter leaves the build root unchanged |
| Builds and artifacts | Rust build coordinator | Only the current job can publish its PDF, map, and diagnostics |
| Panels, zoom, and theme | Svelte | View preferences never modify LaTeX sources |

Keep documents in their original folders. The first milestone should support opening a single file. Store preferences and recovery data in the application data directory. The first release requires no database, server, or account.

## Planned build sequence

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
        Host-->>UI: Send artifact ID and warnings
        UI->>PDF: Load the new version and preserve position
    else Error or cancellation
        Host-->>UI: Send job status and diagnostics
        UI->>PDF: Keep the last valid version
    end
```

Finish saving before starting the process. Stop on conflicts. If the author edits during a build, mark the result as older than the current revision. Combine pending build requests for each project. When canceling a running job, wait for it to release its resources before starting the next one. Discard late events from closed projects and superseded jobs.

## Proposed desktop API

- `open_project` and `open_document` return session IDs and metadata. Rust controls access to the paths chosen in native dialogs.
- `save_document(documentId, revision, expectedDiskVersion, text)` returns the saved revision or reports a conflict. Preserve the byte order mark (BOM) and line endings. If writing the temporary file or replacing the original fails, keep the original file and pending changes.
- `start_build(projectId, revision, profileId)` returns a `buildId`. `cancel_build(buildId)` cancels only that job. A [Tauri channel](https://v2.tauri.app/develop/calling-rust/) carries batched messages and a single final result. Show a summary and limit the amount of log data held in memory.
- `read_preview(artifactId)` returns the bytes of an authorized artifact. Avoid Base64 for large PDFs. Keep the previous version until the new one passes validation. In H3, use the same ID to select the SyncTeX map.
- For LSP, document conversions between protocol positions, CodeMirror offsets, and Rust UTF-8 byte offsets. Test CRLF, accented characters, and characters outside the Basic Multilingual Plane. TeX line numbers start at 1.

## Trust boundaries

Configure [Tauri capabilities](https://v2.tauri.app/security/capabilities/) per window and validate every argument in Rust. Never give the webview unrestricted command execution or arbitrary file access. Check resolved paths, links, and destinations outside the project folder, including those from diagnostics and PDF links. Serve local resources and treat logs as plain text.

Authors must be able to inspect a project without compiling it or starting project tools. The user decides whether to trust a project. Store that choice outside the document. See the [LaTeX build guide](latex.md) for execution details.
