# The workspace

## Single-document editor

The [Windows screenshot](editor.png) shows the current editor. **Open file** uses the native picker. **Open example** creates an editable copy of [Circle Geometry](../apps/desktop/src-tauri/examples/circle.tex) in the app's local data folder on first use. The file tab shows its full path on hover. The footer tracks unsaved changes, cursor position, and file format.

| Action | Windows shortcut |
| --- | --- |
| Open, save, close document | `Ctrl+O`, `Ctrl+S`, `Ctrl+W` |
| Undo, redo | `Ctrl+Z`, `Ctrl+Y` |
| Find and replace | `Ctrl+F` |
| Move between source and outline or toolbar | `F6` |
| Leave the editor in tab order | `Tab` or `Shift+Tab` |
| Show keyboard shortcuts | `F1` |
| Dismiss a dialog or search | `Esc` |

### Desktop check

1. Launch the [Windows build](../README.md#get-started). Use a temporary copy of the example with a UTF-8 BOM, CRLF line endings, spaces, and a Unicode path.
2. Press `Ctrl+O`, select that copy, and verify editor focus and file format. Select **Area** in the outline and verify line 12. Check the source in both themes.
3. Edit, undo back to **Saved**, redo, save, close the document, and reopen it. Verify the changed bytes and original format.
4. Edit again and close the window. Press `Esc` to keep editing. Open another file, choose **Discard**, then cancel the native picker. The buffer must still contain the edits.
5. Change the copy on disk from another editor. Saving in TexCraft Studio must preserve both versions. Verify **Reload from disk** requires confirmation. Edit once more, close the window, choose **Save**, and verify the resulting file.

The H1.2 check passed in Windows WebView2 at 125% system scaling. Playwright also checked keyboard navigation, long names, and wide equations in Chrome at 1440 × 900, 1024 × 720, and a compact 512 × 360 viewport representing the space available at 200% zoom. Actual 200% webview zoom, screen reader behavior, and other operating systems still need verification.

## Planned split view

The main task is writing and checking the result. The layout draws on [Overleaf's viewing modes](https://docs.overleaf.com/navigating-in-the-editor/working-with-the-pdf-viewer/editor-and-pdf-layout-and-sizing). The mockup shows a fictional project in split view.

![TexCraft Studio in light mode with LaTeX source for a geometry example and its PDF](workspace.svg)

### Layout

- **Header.** Show the project name, save status, and one prominent action, *Compile*. Change it to *Cancel* while a build is running. Keep the engine selector secondary. Place occasional actions in a menu or command palette.
- **Left panel.** Provide a collapsible file explorer, a clearly marked main file, and a document outline. Let users inspect long paths in full. Hiding this panel gives the editor more space.
- **Center panel.** Provide document tabs, line numbers, and subtle syntax highlighting. Use CodeMirror for editing. Preserve the selection, history, and scroll position when switching tabs.
- **Right panel.** Show the PDF against a neutral background with page navigation, zoom, and fit-to-width controls. Preserve the page and reading position on refresh. Load only visible and nearby pages. Add a text layer for search and selection.
- **Status bar.** Show build status and cursor position. Make the problems list available on demand. Each diagnostic includes a severity, file, line, message, and action to jump to the source.

## States to design together

| Situation | UI behavior |
| --- | --- |
| No project open | Offer keyboard and mouse access to opening a folder or document |
| No build yet | Keep the editor usable and show how to generate a preview |
| Document changed | Mark the unsaved tab and indicate when the PDF shows an older revision |
| Build running | Keep the PDF visible, offer cancellation, and preserve focus |
| Build failed with a previous PDF available | Label it “Previous PDF,” summarize errors, and offer to jump to the first one |
| Missing tool | Name the program, explain how to set it up, and offer a retry |
| Conflict on disk | Preserve local edits and offer to compare, reload, or save a copy |
| Build canceled | Restore the Compile action without reporting a document error |

## Initial visual guidelines

Use semantic variables for surfaces, text, borders, selection, focus, accent colors, and severity. Start with the light theme below and verify contrast in the desktop webview.

| Use | Starting point |
| --- | --- |
| Paper and editor | `#FFFFFF` |
| Navigation and viewer background | `#F6F8F9` and `#E9EDF0` |
| Primary and secondary text | `#192B35` and `#526471` |
| Primary action and subtle selection | `#096859` and `#DDF1EB` |
| Error | `#B42332` with an icon and text |
| Typography | 13–14 px system UI font and 15–16 px monospace editor font with a line height of 1.55 |
| Spacing | 4, 8, 12, 16, and 24 px increments, subtle dividers, and slightly rounded controls |

Use CSS Grid for panels and Flexbox for toolbars. Allow each area to shrink and scroll independently. When space is tight, collapse the file tree first and offer *Editor*, *Split*, and *PDF* modes. Remember the user's preference when restoring the window. Reserve shadows for separating the page from its background. Plan for dark and high-contrast themes through the same variables, keeping the page legible.

## Verify each visual change

- Test windows at 1440 × 900 and 1024 × 720, system scaling at 125%, and UI zoom at 200%. Check long names, wide equations, many open tabs, and narrow windows. Provide an accessible alternative for any hidden control.
- Complete the workflow using only the keyboard. Proposed shortcuts are `Ctrl+O` to open, `Ctrl+S` to save, `Ctrl+Enter` to compile, and `F6` to move between regions. Check for conflicts with CodeMirror and the operating system. Document how to move focus out of the editor.
- Keep focus visible, give buttons accessible names, and use a logical tab order. Support arrow keys and expose the current value and limits for [adjustable dividers](https://www.w3.org/WAI/ARIA/apg/patterns/windowsplitter/). Pair color with another severity indicator. Announce the final result without reading each log line aloud.
- Check theme changes and motion preferences. Test the actual desktop webview with a keyboard and a screen reader. Document what you tested and what remains unverified.
