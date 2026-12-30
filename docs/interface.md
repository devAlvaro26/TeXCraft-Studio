# The workspace

## Project editor

![Main document, two edited tabs, project files, and the current chapter outline on Windows](project.png)

**Open folder** uses the native picker. Choose a `.tex` or `.ltx` file from **Main document** to open it and mark it as the root for future builds. Open chapters, bibliography files, and other sources from the file tree. Changing tabs or closing a tab preserves the main selection. Closing or replacing the project clears it. Reopen the folder to pick up newly added files.

Each modified tab has a dot. The footer describes the active document. Tab labels include relative paths when names repeat. Hover over a tab to inspect its full path. The close button in the editor toolbar closes the current tab. The one beside the folder name closes the project. If several files have edits, choose **Save all**, **Discard all**, or **Cancel**. A failed save stops the operation and selects the affected file. Any files already saved stay saved.

**Open file** replaces the workspace with a [single document](editor.png). **Open example** creates an editable copy of [Circle Geometry](../apps/desktop/src-tauri/examples/circle.tex) in the app's local data folder on first use.

| Action | Windows shortcut |
| --- | --- |
| Open a project folder | `Ctrl+Shift+O` |
| Open, save, close document | `Ctrl+O`, `Ctrl+S`, `Ctrl+W` |
| Save all modified files | `Ctrl+Shift+S` |
| Compile the selected main or standalone document | `Ctrl+Enter` |
| Previous or next tab | `Ctrl+Page Up`, `Ctrl+Page Down` |
| Navigate while focused on a tab | Left or right arrow, `Home`, `End` |
| Undo, redo | `Ctrl+Z`, `Ctrl+Y` |
| Find and replace | `Ctrl+F` |
| Move between source and sidebar or toolbar | `F6` |
| Leave the editor in tab order | `Tab` or `Shift+Tab` |
| Show keyboard shortcuts | `F1` |
| Dismiss a dialog or search | `Esc` |

### Desktop check

#### Build check

1. Copy the [reference project](../crates/texcraft-core/tests/fixtures/references). Select `main.tex` as the main document and edit `parts/data.tex`. Press `Ctrl+Enter`. Cancel the trust dialog and verify the edit remains unsaved.
2. Press `Ctrl+Enter` again and choose **Trust and compile**. Verify that the chapter saves, the editor keeps focus, and the status changes to **PDF ready**. Open **Build log** to check the engine options. Export to a new PDF and check the edited content and the reference to Section 1.
3. Add `\TeXCraftUndefined` on line 2 of the chapter. Compile again. Check the chapter name and line number in the error message and verify **Export previous PDF** remains available.
4. Undo the error and compile. Type while the job runs, then choose **Cancel**. Verify the new edit remains unsaved. Start another build and close the project while it runs. The next workspace must start without build results.
5. Launch a separate test process with Perl and Git absent from its PATH. Verify the missing-Perl explanation and **Retry**. Leave the user's environment unchanged.

The [Windows screenshot](build.png) shows a successful build. Progress uses a labeled indeterminate indicator and a status message. The log opens on demand and stays outside the live region. The previous PDF remains exportable after errors and cancellation. The in-app PDF viewer is planned for H2.2.

#### Project check

1. Copy the [reference project](../crates/texcraft-core/tests/fixtures/references) to a temporary path with spaces and Unicode characters. Open its folder. Choose `main.tex` in **Main document**.
2. Open `parts/data.tex` and edit the second line. Select the inserted text. Switch to the main document and make another edit. Return to the chapter, verify the selection, undo, redo, and save. Check the original file format and verify the main file on disk is unchanged.
3. Add enough lines to scroll, move to the end of the chapter, and switch tabs twice. Check that the viewport and main document selection survive. Close the window and cancel. Check both edits.
4. Choose **Open folder**, then **Discard all**, then cancel the native picker. Verify both tabs still have their edits.
5. Modify the chapter from another editor. Close the project and choose **Save all**. With the main tab first, the main edit should save. The conflicting chapter should stay open and preserve both versions. Confirm a reload, close the chapter, and check the main tab and selection.

The Windows release passed this check in WebView2 at 125% system scaling. Chrome tests also covered a delayed Save all, duplicate names, and keyboard navigation through eleven tabs in a narrow window.

#### Standalone document check

1. Launch the [Windows build](../README.md#get-started). Use a temporary copy of the example with a UTF-8 BOM, CRLF line endings, spaces, and a Unicode path.
2. Press `Ctrl+O`, select that copy, and verify editor focus and file format. Select **Area** in the outline and verify line 12. Check the source in both themes.
3. Edit, undo back to **Saved**, redo, save, close the document, and reopen it. Verify the changed bytes and original format.
4. Edit again and close the window. Press `Esc` to keep editing. Open another file, choose **Discard**, then cancel the native picker. The buffer must still contain the edits.
5. Change the copy on disk from another editor. Saving in TeXCraft Studio must preserve both versions. Verify **Reload from disk** requires confirmation. Edit once more, close the window, choose **Save**, and verify the resulting file.

The H1.2 check passed in Windows WebView2 at 125% system scaling. Playwright also checked keyboard navigation, long names, and wide equations in Chrome at 1440 × 900, 1024 × 720, and a compact 512 × 360 viewport representing the space available at 200% zoom. Actual 200% webview zoom, screen reader behavior, and other operating systems still need verification.

## Planned split view

The main task is writing and checking the result. The layout draws on [Overleaf's viewing modes](https://docs.overleaf.com/navigating-in-the-editor/working-with-the-pdf-viewer/editor-and-pdf-layout-and-sizing). The mockup shows a fictional project in split view.

![TeXCraft Studio in light mode with LaTeX source for a geometry example and its PDF](workspace.svg)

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
