---
name: texcraft-ui
description: Design, implement, or review the TexCraft Studio desktop UI in Svelte and TypeScript, the CodeMirror editor, the PDF.js viewer, and keyboard workflows. Use for visual design, accessibility, and interactions between panels.
---

# TexCraft interface

Always use US English (`en-US`) for all work and communication, including UI text, accessibility labels, and mockups. Follow the [project language policy](../../../AGENTS.md#required-language).

Read the [workspace design guide](../../../docs/interface.md) and choose a concrete task an author performs. Check which components exist before changing dependencies or components.

1. Reproduce the task and record the focus location, active document, and revision shown in the PDF. Preserve them across layout changes. If `modern-web-guidance` is available, consult the relevant platform pattern.
2. Keep editing in CodeMirror. Apply transactions and unsubscribe when components unmount. In the viewer, cancel obsolete rendering tasks and preserve the page and zoom. Each panel maintains its own scroll position and selection.
3. Reuse semantic variables and native controls. Keep the primary action visible with long names and display scaling. Give adjustable dividers accessible names and keyboard controls. Keep the toolbar visually secondary to the document.
4. When changing build states, check first use without a PDF, a successful build, a failure with a previous PDF, and cancellation. Announce a summary when the build ends and make the log available on demand. Preserve editor focus when events arrive.
5. Test keyboard navigation, zoom, and narrow windows as described in the guide. Once the UI runs, provide a screenshot or reproducible visual comparison using fictional documents. Distinguish browser checks from desktop webview checks.

Coordinate Tauri command changes with `$texcraft-rust`. Never interpret document content as application HTML.
