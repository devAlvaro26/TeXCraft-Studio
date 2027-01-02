# The workspace

## Project editor

![Main document, two edited tabs, project files, and the current chapter outline on Windows](project.png)

**Open folder** uses the native picker. Choose a `.tex` or `.ltx` file from **Main document** to open it and mark it as the root for future builds. Open chapters, bibliography files, and other sources from the file tree. Changing tabs or closing a tab preserves the main selection. Closing or replacing the project clears it. Reopen the folder to pick up newly added files.

Each modified tab has a dot. The footer describes the active document. Tab labels include relative paths when names repeat. Hover over a tab to inspect its full path. The close button in the editor toolbar closes the current tab. The one beside the folder name closes the project. If several files have edits, choose **Save all**, **Discard all**, or **Cancel**. A failed save stops the operation and selects the affected file. Any files already saved stay saved.

**Open file** replaces the workspace with a [single document](editor.png). **Open example** creates an editable copy of [Circle Geometry](../apps/desktop/src-tauri/examples/circle.tex) in the app's local data folder on first use.

### Recover unsaved changes

After an unexpected exit, the welcome screen groups drafts by project. **Restore** opens the group as unsaved, undoable edits. Select the main document again before compiling. Press `Esc` to leave the backups available on the welcome screen. Opening and closing the same original separately preserves a dismissed backup. If that backup prevents a new one, save your current work manually.

If a file changed on disk, review the recovered text. **Save** (`Ctrl+S`) on the affected tab writes your version. **Reload from disk** discards your edits after confirmation. Dismissing the warning does not allow **Save all** or **Compile** to overwrite the external version. **Save copy** writes to a new filename if the original is unavailable. A failed group restore offers a separate copy for each draft. **Discard** removes the selected backups.

Backups include plain text and original paths in local app data. They are limited to 16 MiB per JSON file and run after a 1.2-second typing pause. A crash before a write finishes can lose the latest edits.

### Keyboard shortcuts

| Action | Windows shortcut |
| --- | --- |
| Open a project folder | `Ctrl+Shift+O` |
| Open, save, close document | `Ctrl+O`, `Ctrl+S`, `Ctrl+W` |
| Save all modified files | `Ctrl+Shift+S` |
| Compile the selected main or standalone document | `Ctrl+Enter` |
| Show the source position in the PDF or return from the preview | `Ctrl+J` |
| Open the source at a PDF point | `Ctrl+click` |
| Complete a reference with TexLab | `Ctrl+Space` |
| Open the definition at the cursor with TexLab | `F12` |
| Previous or next tab | `Ctrl+Page Up`, `Ctrl+Page Down` |
| Navigate while focused on a tab | Left or right arrow, `Home`, `End` |
| Undo, redo | `Ctrl+Z`, `Ctrl+Y` |
| Find and replace | `Ctrl+F` |
| Cycle between source, preview, and sidebar or toolbar | `F6` |
| Resize a focused split divider | Left or right arrow, `Home`, `End` |
| Jump from a focused build error to the source | `Enter` or `Space` |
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

Progress uses a labeled indeterminate indicator and a status message. The log opens on demand and stays outside the live region. The previous PDF remains exportable after errors and cancellation.

#### Bibliography check

1. Open a copy of the [citation project](../crates/texcraft-core/tests/fixtures/citations). Select `main.tex` and open `sources/library.bib`. Choose `menabrea1843` in **Citation keys** with the keyboard. The cursor should move to line 1. This list recognizes entries whose type, key, and first comma appear together on one line.
2. Change that key to `other` and press `Ctrl+Enter`. Approve the trusted copy. Check that the summary names the unresolved key, the cursor stays in the bibliography, the current PDF shows `[?]`, and **Export PDF** is available.
3. Restore `menabrea1843` and compile again. The warning should clear. Check for `[1]` in the sentence and Menabrea in the references.
4. Choose `biber.tex` as the main document and repeat the edit and repair. With this style the unresolved citation displays as `[menabrea1843]`. Check that the database and source files are the only files in the copied project.

![The BibTeX editor lists the key “other” while the build summary identifies the missing key “menabrea1843”](citations.png)

#### Illustrated report check

1. Open a copy of the [illustrated report](../crates/texcraft-core/tests/fixtures/illustrated). Select `main.tex` and open `chapters/signal.tex`. Change `\index{amplitude}` on line 2 to `\index{signal!wave!amplitude!unit}`. Compile and confirm the trusted copy.
2. Verify that the summary reports one rejected entry and **Export PDF** is available. Open **Build log** and look for the MakeIndex input error. Check that the preview shows Figure 1.1 on page 2 and that only “sampling” appears in the index on page 3.
3. Restore `\index{amplitude}` and compile. The warning should clear. Check the index for “amplitude, 2” and “sampling, 1, 2”. The first page should refer to Figure 1.1 on page 2.
4. Change `wave.png` to `absent.png` on line 7 and compile. The previous PDF should remain available. Activate the error and verify that the editor selects line 7. Restore the image path, compile, and check that the source folder still contains only the original files.

![An included chapter and its sampled sine wave in the Windows PDF preview](illustrated.png)

#### Build profiles and fonts check

1. Copy the [fonts project](../crates/texcraft-core/tests/fixtures/fonts) to a temporary folder and open it. Confirm the toolbar **LaTeX engine** selector defaults to **pdfLaTeX**. Choose `pdflatex.tex` as **Main document**, compile, confirm trust, and check the Typeface specimen PDF and SyncTeX navigation from `sections/specimen.tex` line 2.
2. Choose `unicode.tex` as **Main document** and compile with **pdfLaTeX**. Verify the build fails with the `fontspec` engine message in plain text without opening files outside the project or re-prompting for trust.
3. Switch the **LaTeX engine** selector to **XeLaTeX** and compile. Verify the selector disables during the build, the progress message names XeLaTeX, the PDF renders `Résumé: Sans-serif caption — mono_code`, and SyncTeX navigates `sections/specimen.tex` in both directions.
4. Switch to **LuaLaTeX**. Confirm the summary notes `Engine changed since build` while keeping the XeLaTeX preview readable. Compile and verify the preview updates and the note clears.
5. Replace `lmroman10-regular.otf` with `TeXCraftMissingFont` and compile. Verify the previous PDF stays readable, the clickable error mentions `TeXCraftMissingFont`, and activating it moves the cursor to `unicode.tex`. Repeat with `\usepackage{texcraftmissingpkg}`, then close the project and confirm a new workspace starts on **pdfLaTeX**.

#### Preview check

1. Use the disposable reference project from the [build check](#build-check). Compile from `parts/data.tex` and look for the edited formula and the reference to Section 1 in the preview. Check that the editor keeps focus. Press `F6` to focus the preview, zoom in, and scroll horizontally and vertically.
2. Add `\TeXCraftUndefined` on line 2. Compile again and verify **Previous PDF** remains readable. Switch to `main.tex`, then activate the underlined **Undefined control sequence** error. Verify that `parts/data.tex` opens at line 2, column 1. Undo the mistake and add a distinctive phrase.
3. Recompile. Verify the phrase appears at the same zoom and reading position. Make another edit and press `Ctrl+Enter` twice quickly. Only the current build should run. Cancel a subsequent build, confirm the last PDF stays visible, and close the project. Its preview and errors must disappear.
4. With a multipage document, check the page field, previous and next buttons, fit to width, and both themes. Resize the divider by keyboard and pointer. At narrow widths, switch between the editor and PDF using the status bar.

#### Navigation check

1. Copy the [reference project](../crates/texcraft-core/tests/fixtures/references). In `main.tex`, insert `\newpage` on its own line before `\input{parts/data}`. Open the copy as a folder and select the main file. Leave the chapter closed.
2. Shorten `\ref{sec:data}` to `\ref{sec:d}`. With the cursor after the `d`, press `Ctrl+Space`. Review the local tool prompt and choose **Complete label**. Accept `sec:data` with `Enter`. This should work before any build. Press `F12` inside the label. Verify the app opens `parts/data.tex` at the label.
3. Put the cursor on line 2 of the chapter. Compile the project and zoom in twice. Press `Ctrl+J`. The preview should focus page 2 and mark the circle area formula. Press `Ctrl+J` again and check line 2, column 1.
4. Choose **Rotate clockwise**, then **Show in PDF**. Switch to the main tab and `Ctrl+click` the highlighted point. The chapter should reopen at line 2 with the same zoom. Edit the chapter and check that the marker disappears and the previous PDF stays readable.

![A highlighted SyncTeX location on page 2 beside its LaTeX source](navigation.png)

#### Project check

1. Copy the [reference project](../crates/texcraft-core/tests/fixtures/references) to a temporary path with spaces and Unicode characters. Open its folder. Choose `main.tex` in **Main document**.
2. Open `parts/data.tex` and edit the second line. Select the inserted text. Switch to the main document and make another edit. Return to the chapter, verify the selection, undo, redo, and save. Check the original file format and verify the main file on disk is unchanged.
3. Add enough lines to scroll, move to the end of the chapter, and switch tabs twice. Check that the viewport and main document selection survive. Close the window and cancel. Check both edits.
4. Choose **Open folder**, then **Discard all**, then cancel the native picker. Verify both tabs still have their edits.
5. Modify the chapter from another editor. Close the project and choose **Save all**. With the main tab first, the main edit should save. The conflicting chapter should stay open and preserve both versions. Confirm a reload, close the chapter, and check the main tab and selection.

The Windows release passed this check in WebView2 at 125% system scaling. Chrome tests also covered a delayed Save all, duplicate names, and keyboard navigation through eleven tabs in a narrow window.

#### Crash recovery check

1. Open a disposable project copy, open two tabs, and edit both without saving. Wait two seconds so the recovery backups are written.
2. Terminate the desktop process without closing cleanly, then relaunch TeXCraft Studio. Confirm the **Recover unsaved changes** dialog opens automatically and lists the project and both files.
3. Press `Esc` to dismiss the dialog and verify the Welcome screen shows **Recover unsaved changes**. Reopen the dialog and choose **Restore**.
4. Confirm both tabs open as **Unsaved changes**, the files on disk remain unchanged, `Ctrl+Z` reverts to the disk text, and compiling still prompts for workspace trust.
5. Change one original externally before restoring. Dismiss its warning, choose the main document, and try **Compile** and **Save all**. Both should select the conflicting tab with its recovered text intact. Resolve it explicitly with **Save** or **Reload from disk**.
6. Delete a disposable original and use **Save copy**. Verify that an existing destination cannot be overwritten. With a separate backup, make an original unreadable after the dialog opens. Confirm that a failed restore shows an error inside the dialog and offers a copy of each file.
7. Discard a draft and restart. Verify it stays gone. In **About TeXCraft Studio**, check the version against the running build and inspect the license notices.

#### Standalone document check

1. Launch the [Windows build](../CONTRIBUTING.md#set-up-a-checkout). Use a temporary copy of the example with a UTF-8 BOM, CRLF line endings, spaces, and a Unicode path.
2. Press `Ctrl+O`, select that copy, and verify editor focus and file format. Select **Area** in the outline and verify line 12. Check the source in both themes.
3. Edit, undo back to **Saved**, redo, save, close the document, and reopen it. Verify the changed bytes and original format.
4. Edit again and close the window. Press `Esc` to keep editing. Open another file, choose **Discard**, then cancel the native picker. The buffer must still contain the edits.
5. Change the copy on disk from another editor. Saving in TeXCraft Studio must preserve both versions. Verify **Reload from disk** requires confirmation. Edit once more, close the window, choose **Save**, and verify the resulting file.

The H1.2 check passed in Windows WebView2 at 125% system scaling. Playwright also checked keyboard navigation, long names, and wide equations in Chrome at 1440 × 900, 1024 × 720, and a compact 512 × 360 viewport representing the space available at 200% zoom. Actual 200% webview zoom, screen reader behavior, and other operating systems still need verification.

## Working with the PDF

![Windows split view with LaTeX source and the compiled circle geometry chapter](preview.png)

The first successful build adds **Editor**, **Split**, and **PDF** controls in the status bar. The default split view keeps the editor on the left. Drag the divider or focus it and use the arrow keys to give the source 40% to 60% of the space. The sidebar collapses first as the window narrows. Below 760 CSS pixels, switch between **Editor** and **PDF**. Widening the window restores the split if it is still selected.

Type a page number and press `Enter`, use the arrows, or scroll through the document. Use **Zoom in** and **Zoom out** for a fixed scale from 25% to 400%. **Fit to width** follows the pane as it resizes. You can select text on rendered pages. Use **Rotate clockwise** to turn every page by 90 degrees. View settings leave the exported file unchanged.

**Previous PDF** marks an older result while you edit or rebuild and after a failed or canceled build. If the preview cannot load, use **Retry** or export the PDF. Select an underlined diagnostic to focus the reported line. Unknown paths remain plain text. If edits have moved the problem, compile again to update the line number.

### Navigating and completing references

**Show in PDF** uses the source line at the cursor. The green ring shows the point reported by SyncTeX. Hold `Ctrl` and click anywhere on a rendered page to go back to the corresponding source. Keyboard users can focus the preview with `F6`, scroll, and press `Ctrl+J`. If a highlighted point is visible on the current page, it takes precedence over the center of the viewport. Missing maps, failed builds, and subsequent edits leave the PDF readable.

SyncTeX positions can be approximate near floating figures. In the illustrated report, SyncTeX 1.5 mapped line 2 to the paragraph on page 2, then mapped that point back to the image on line 7. The standalone utility returned the same result.

**Label tools** uses the local TexLab executable. Before the first build, the dialog explains what TexLab can read. Choosing an action authorizes label requests for that workspace. Compiling still requires its own trust decision. A workspace already trusted for builds also allows label requests. Suggestions are available inside `\ref`, `\eqref`, `\pageref`, `\autoref`, `\cref`, `\Cref`, and `\nameref`. Accepting one edits just the label, and `Ctrl+Z` undoes that edit.

![TexLab suggests a label in an unsaved reference](labels.png)

## Workspace states

| Situation | UI behavior |
| --- | --- |
| No project open | Offer keyboard and mouse access to opening a folder or document, plus a recovery button if crash backups exist |
| Recovery backups available | Prompt on startup to restore unsaved edits without modifying disk files, save a copy of missing originals, or discard backups |
| No build yet | Keep the editor usable and show how to generate a preview |
| Document changed | Mark the unsaved tab and indicate when the PDF shows an older revision |
| Engine changed since build | Note the engine change in the build summary while keeping the current PDF and SyncTeX map paired until you rebuild |
| Build running | Keep the PDF visible, offer cancellation, and preserve focus |
| PDF ready with an unresolved citation | Name the first recognized key in the summary and keep the new PDF available |
| MakeIndex rejected entries | Show the count and keep the current PDF available. Include the transcript in the build log |
| Build failed with a previous PDF available | Label it “Previous PDF,” summarize errors, and offer to jump to the first one |
| Missing tool | Name the program, explain how to set it up, and offer a retry |
| Conflict on disk | Preserve local edits and require confirmation before reloading from disk |
| Build canceled | Restore the Compile action without reporting a document error |

## Visual guidelines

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
