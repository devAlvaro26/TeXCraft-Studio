---
name: texcraft-rust
description: Implement or review the TexCraft Rust core and desktop adapters, including domain types, errors, I/O, concurrency, and Tauri IPC. Use for Rust code changes or contracts shared with TypeScript.
---

# Rust in TexCraft

Always use US English (`en-US`) for all work and communication. Follow the [project language policy](../../../AGENTS.md#required-language).

Check the [architecture](../../../docs/architecture.md) to identify which component owns the state you are changing. Distinguish existing modules from planned ones.

- Keep deterministic transformations in `texcraft-core`. Use private modules and re-export only the public contract. Extract another library when a dependency or consumer warrants it.
- Model mutually exclusive states with an `enum`. Keep `PathBuf` and `OsStr` until the presentation layer. Treat filenames from logs as unvalidated text. In production, propagate recoverable failures with `Result` and enough context to distinguish I/O errors, missing tools, cancellations, and TeX diagnostics.
- In Tauri, convert transport types to domain types, check project IDs, and delegate the operation. Avoid blocking the window thread or holding a lock across an await point. When changing messages, test Rust and TypeScript conversions, including optional fields, units, and versions.
- For asynchronous operations, test responses arriving after an edit, cancellation, or session close. A stale result must never overwrite newer state. For saves, test failures before the original file is replaced.
- Use `$texcraft-latex` for changes to TeX processes or logs. For UI changes, apply `$texcraft-ui` to the visual work.

Test public behavior first. For bug fixes, include a case that fails with the previous implementation. Run the Rust checks in [AGENTS.md](../../../AGENTS.md). Report any platform dependencies and what you verified.
