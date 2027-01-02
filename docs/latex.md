# Local LaTeX builds

## Build policy and diagnostics

[The Rust core](../crates/texcraft-core/src/latexmk.rs) detects MiKTeX or TeX Live from an engine's `--version` banner and selects `latexmk` options and environment overrides for each distribution and engine (`pdfLaTeX`, `XeLaTeX`, or `LuaLaTeX`). [The log parser](../crates/texcraft-core/src/diagnostics.rs) recognizes `file:line: message` records, preserves the colon in a Windows drive letter, joins `(package)` continuation lines for package/class errors such as `fontspec`, pairs `! LaTeX Error: File ... not found.` messages with the following `Emergency stop.` record, and returns a positive line number. It tries to reconstruct paths wrapped at 79 or 80 bytes, the widths observed in MiKTeX. This heuristic may require checking the original log for other widths, encodings, or multiline messages. The [desktop compiler](../apps/desktop/src-tauri/src/build/mod.rs) uses this shared policy across all three engines and both distributions.

## Desktop setup

Select **pdfLaTeX** (default), **XeLaTeX**, or **LuaLaTeX** in the toolbar, then choose **Compile** or press `Ctrl+Enter` in an open document or project. Check the target and engine in the trust prompt. Only approve sources and included files that you trust. TeXCraft Studio remembers the decision for the current workspace in memory, including across engine changes.

| Report | What to check |
| --- | --- |
| Engine unavailable | Install MiKTeX or TeX Live with the selected engine (`pdflatex`, `xelatex`, or `lualatex`) and place its bin directory first on PATH. Check `<engine> --version`. |
| Unsupported distribution | Ensure the selected engine banner identifies MiKTeX or TeX Live and place that distribution first on PATH. |
| Missing Perl | Required on PATH for MiKTeX (`perl -v`). On Windows the app also looks for Perl relative to Git on PATH. Windows TeX Live bundles its own Perl inside `tlpkg/tlperl`, verified through `latexmk -norc -v`. |
| Missing or broken latexmk | Install `latexmk` in MiKTeX Console or TeX Live (plus Perl where required). Check `latexmk -norc -v`. |
| Missing format | Prepare `<engine>.fmt` in MiKTeX Console or TeX Live. Check `kpsewhich --engine=<format-engine> <engine>.fmt` (`pdftex`/`pdflatex.fmt`, `xetex`/`xelatex.fmt`, `luahbtex`/`lualatex.fmt`). |

Restart the app after changing PATH. **Retry** runs fresh checks. On mixed PATHs, the host prefers `kpsewhich`, `latexmk`, and child process binaries from the selected engine's bin directory. Git's bundled Perl is a fallback when a standalone Perl executable is missing. The host extends PATH (and sets `max_print_line=4096` for TeX Live) only for its child processes. It never installs tools or changes the global environment.

The host accepts main filenames ending in `.tex` or `.ltx` that contain letters, numbers, spaces, underscores, periods, parentheses, or hyphens. A leading hyphen is rejected so a filename cannot become an option. For a project, choose **Main document** before building. The active chapter does not change this target.

| Tool | Purpose |
| --- | --- |
| MiKTeX or TeX Live | Provide local engines, formats, and packages |
| pdfLaTeX | Serve as the baseline engine for conventional articles |
| XeLaTeX and LuaLaTeX | Support projects with specific font and Unicode requirements |
| [latexmk](https://ctan.org/pkg/latexmk) and Perl | Coordinate build passes and auxiliary tools based on document dependencies |
| BibTeX or Biber | Process the project's bibliography |
| [SyncTeX](https://manpages.debian.org/testing/texlive-binaries/synctex.1.en.html) | Map source locations to PDF positions and back |

All eight core integration tests passed with pdfLaTeX, XeLaTeX, and LuaLaTeX on **Windows with MiKTeX 26.5 (`MiKTeX-pdfTeX 4.27`, `MiKTeX-XeTeX 4.18`, `LuaHBTeX 1.25.7`) and latexmk 4.90**. Rust unit tests also validate TeX Live detection, command options, `max_print_line=4096` environment overrides, mixed-PATH tool resolution, and bundled-Perl fallback. The live integration matrix has only been run with MiKTeX. See the [verification record](roadmap.md#verification-record).

## Incremental builds

The desktop host reuses a temporary build cache outside the source folder for repeated builds of the same workspace root, main document, engine, and TeX distribution. After each successful build, the host snapshots independent copies of `<stem>.pdf` and `<stem>.synctex.gz` into a fresh immutable output directory so subsequent warm builds, failures, or cancellations never overwrite or truncate the previous PDF or its SyncTeX map.

Before a warm build, Rust checks the project-local files recorded in `.fdb_latexmk`. It skips linked and out-of-project paths. For files up to 64 MiB, SHA-256 fingerprints detect edits even when size and timestamps are unchanged. Larger files use size and modification time, so a replacement that preserves both can go unnoticed. Close and reopen the project to force a cold build if needed.

Rust resets changed or deleted records in the temporary database. The source files stay untouched by this check. A missing, oversized (over 8 MiB), or non-UTF-8 database prevents reuse. The host also drops the cache when it cannot identify any project dependencies. A successful PDF remains available even when caching is unavailable.

Changing targets, changing distributions, or failing or canceling compilation discards the mutable cache. A preflight failure can retain an untouched cache. The current PDF and map remain paired on engine changes and build errors. Changing the main document clears the previous output. MakeIndex warnings use the main job's `.ilg` when a MakeIndex rule is present or the database is unavailable.

Observed end-to-end desktop timings on Windows with MiKTeX 26.5, pdfLaTeX, and `latexmk 4.90` for the illustrated report with a local `.sty` package (including tool probes):

| Build | Incremental | `latexmk` rule passes | Duration |
| --- | --- | --- | --- |
| Cold build | No | 3 | 2875 ms |
| Warm unchanged rebuild | Yes | 0 | 1569 ms |
| Warm same-size, same-mtime chapter edit | Yes | 2 | 2099 ms |
| Warm same-size, same-mtime `.sty` edit | Yes | 1 | 2072 ms |
| Warm PNG image replacement | Yes | 2 | 2099 ms |

## Build profiles and fonts

The [fonts project](../crates/texcraft-core/tests/fixtures/fonts) pairs two main documents with one shared section (`sections/specimen.tex`):

- **`pdflatex.tex`** loads `[T1]{fontenc}` and `lmodern`, embedding Type 1 Latin Modern roman, bold, sans-serif, and monospace fonts under **pdfLaTeX**.
- **`unicode.tex`** loads `fontspec` and selects OpenType Latin Modern `.otf` files directly (`lmroman10-regular.otf`, `lmroman10-bold.otf`, `lmsans10-regular.otf`, and `lmmono10-regular.otf`), embedding `CID Type 0C` OpenType fonts under **XeLaTeX** and **LuaLaTeX** without relying on system font registration.

Compiling `unicode.tex` with **pdfLaTeX** fails offline with `Fatal Package fontspec Error: The fontspec package requires either XeTeX or LuaTeX.` (plain-text diagnostic because `fontspec.sty` lives outside the project). Missing OpenType fonts (`\setmainfont{...}`), missing TFM fonts under pdfLaTeX, and missing `.sty` packages fail offline without invoking MiKTeX's automatic package installer and report project-scoped diagnostics when the error originates inside the workspace.

## Figures and indexes

The [illustrated report](../crates/texcraft-core/tests/fixtures/illustrated) uses `graphicx`, `makeidx`, and the local `makeindex` executable. Select `main.tex`. Its `\include{chapters/signal}` loads a chapter that references `figures/wave.png` relative to the main document. The PNG stays on disk and does not appear in the source list.

Use `\makeindex` in the preamble, `\index{term}` at each occurrence, and `\printindex` where the index belongs. In the tested desktop build, latexmk created the chapter's auxiliary directory, ran MakeIndex 2.18 on `main.idx`, and repeated LaTeX until the page numbers settled. The PDF, SyncTeX map, chapter auxiliary file, and index files stayed in the job's temporary directory.

MakeIndex can omit entries and still exit successfully. The build summary shows the number of rejected entries when the last 48 KiB of the main `.ilg` transcript contain a recognizable input summary. Open **Build log** to inspect the transcript. Its line numbers refer to the generated `.idx` file, so they cannot identify a line in a chapter. The app does not check custom index names, other index processors, or every possible warning.

## Bibliographies

Use the [citation project](../crates/texcraft-core/tests/fixtures/citations) to try either workflow. Both main documents cite `menabrea1843` from `sources/library.bib`. Choose the main file in the sidebar. The document determines which tool latexmk runs.

| Main document | Local prerequisites | Expected result |
| --- | --- | --- |
| `main.tex` | BibTeX and the `plain` bibliography style | A numeric citation and a reference generated from the BibTeX database |
| `biber.tex` | Biber, a compatible biblatex package, and its dependencies including logreq | A numeric citation and a bibliography printed by biblatex |

The tested versions were BibTeX 0.99e, Biber 2.24, and biblatex 3.23. Prepare packages before working offline. During testing, an explicit `kpsewhich logreq.sty` lookup installed the missing package through MiKTeX's automatic installer. Avoid probing for missing packages that way. The app checks the engine format and passes `-disable-installer` to the engine. Other programs have their own settings.

An initial run may warn about a missing citation while latexmk is still resolving dependencies. After a successful build, the app checks the first 8 MiB of the **final engine log** for a single-line `LaTeX Warning: Citation` record. It shows the first unresolved key, shortened after 80 characters. An input line without a filename cannot identify the right chapter, so this warning has no source link. Check **Build log** for additional keys, wrapped messages, other warning formats, or backend errors. Fix the citation or the database entry and compile again.

## Local navigation tools

After a successful build, `synctex view` maps the current source line to a PDF point and `synctex edit` maps a PDF point back to a source. Each command runs from the main file's directory with an eight-second timeout. The viewer stays available if the executable or map is missing. Build again after editing to refresh the mapping.

For reference completion and definition jumps, put the [TexLab executable](https://github.com/latex-lsp/texlab/releases) on PATH and restart the app. Check `texlab --version`. It is optional and is never installed by the app. Label commands use the open editor buffers, including unsaved edits. Each request has a ten-second timeout. Like the build tools, both executables must resolve outside the project.

## Run the tests on Windows

Check which programs PowerShell resolves. The latexmk executable can be present but fail to start if its [script interpreter is missing](https://miktex.org/kb/fix-script-engine-not-found).

```powershell
Get-Command pdflatex, xelatex, lualatex, latexmk, kpsewhich, synctex, perl, bibtex, biber, makeindex, pdftotext, pdfimages, pdffonts, texlab -ErrorAction SilentlyContinue
pdflatex --version
xelatex --version
lualatex --version
latexmk -norc -v
```

On the development machine, MiKTeX could not find Perl on the usual `PATH`. The Perl installation bundled with Git for Windows ran the tests successfully. The following block temporarily adds that directory if necessary. It runs each engine's core fixtures and then runs the desktop tests once.

```powershell
$previousPath = $env:Path
$previousEngine = $env:TEXCRAFT_TEST_ENGINE
try {
    if (-not (Get-Command perl -ErrorAction SilentlyContinue)) {
        $gitTools = Join-Path $env:ProgramFiles 'Git\usr\bin'
        if (Test-Path -LiteralPath (Join-Path $gitTools 'perl.exe')) {
            $env:Path += ";$gitTools"
        }
    }
    latexmk -norc -v
    if ($LASTEXITCODE -ne 0) { throw 'Check your latexmk and Perl installations.' }
    foreach ($engine in 'pdflatex', 'xelatex', 'lualatex') {
        $env:TEXCRAFT_TEST_ENGINE = $engine
        cargo test --locked --test latexmk -- --ignored --test-threads=1
        if ($LASTEXITCODE -ne 0) { throw "The $engine fixtures failed." }
    }
    cargo test --locked -p texcraft-desktop -- --ignored --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'The desktop build test failed.' }
} finally {
    $env:Path = $previousPath
    $env:TEXCRAFT_TEST_ENGINE = $previousEngine
}
```

The full run requires the bibliography, font, and index tools above, SyncTeX, and TexLab. The core tests also use `pdftotext` to check rendered references, `pdfimages -list` to verify the embedded plot, and `pdffonts` to inspect embedded Type 1 and OpenType fonts. These PDF inspection tools are test dependencies only. The test block assumes a standard Git installation. The desktop app discovers the Git executable through PATH.

Append `--skip texlab_completes` to the desktop command if TexLab is unavailable. To skip a missing bibliography backend, append `--skip biber` or `--skip bibtex` to both test commands. Use `--skip illustrated` if the illustration or index prerequisites are missing.

For a single-engine core run, set `$env:TEXCRAFT_TEST_ENGINE` to `pdflatex`, `xelatex`, or `lualatex` before running the first Cargo command. The default is `pdflatex`. The desktop suite selects its own engines.

**First use of MiKTeX.** Before starting latexmk, the tests and desktop host run `kpsewhich` to check whether the selected engine's format already exists (`pdftex`/`pdflatex.fmt`, `xetex`/`xelatex.fmt`, or `luahbtex`/`lualatex.fmt`). If the format is missing, the build stops with setup guidance. MiKTeX's format builder can enable its own installer even when the engine receives `-disable-installer`. During the initial LuaLaTeX validation, this caused an automatic installation of `lua-uni-algos`. Prepare formats and packages separately from routine builds. Engine options alone cannot guarantee offline operation.

## What the fixtures verify

Each [core test](../crates/texcraft-core/tests/latexmk.rs) copies only its fixture files to a new directory with a long name and spaces under `target/texcraft-tests/`. The results remain there for inspection.

- **`references`** includes another file and contains a forward reference. The test checks the PDF header, the label in the auxiliary file, the absence of unresolved reference warnings in the final log, and the compressed SyncTeX map.
- **`illustrated`** checks Figure 1.1 on page 2, the embedded 960 × 400 plot, and the page numbers in the generated index on page 3. The desktop test uses a path with spaces and accented characters. It checks a rejected entry, a repair, a missing image, and preservation of existing PDF, index, and chapter auxiliary files.
- **`citations`** runs each main document separately. The tests check the generated bibliography, auxiliary citation record, final log, and SyncTeX map. They extract the text of the PDF and look for “paper [1].”, Menabrea, and 1843. The desktop tests also remove the matching key, verify the warning, and repair the database while keeping generated files outside the source folder.
- **`fonts`** verifies Type 1 Latin Modern fonts under pdfLaTeX (`pdflatex.tex`) and OpenType `CID Type 0C` Latin Modern fonts under XeLaTeX and LuaLaTeX (`unicode.tex`), along with `pdftotext` text extraction and the compressed SyncTeX map. A companion test checks offline failure diagnostics for a missing package, a missing TFM or OpenType font, and `fontspec` compiled with pdfLaTeX. The desktop test exercises all three engines in one accented workspace path, checking trust preservation, fresh PDF and SyncTeX round trips, clickable missing-dependency diagnostics, and source folder isolation.
- **`error`** includes an undefined command. The test expects a failure exit code and checks that the log identifies the actual file `parts/broken.tex`, line 2, and the expected message. Comparing the complete path catches truncated paths that still end in the right filename.

The [desktop integration test](../apps/desktop/src-tauri/src/build/tests.rs) uses a separate temporary project. It checks PDF and SyncTeX output, export to a new file, protection of an existing PDF, matching a line 2 error to the correct catalog entry, cancellation, and byte-for-byte access to the previous PDF for preview.

The [navigation tests](../apps/desktop/src-tauri/src/session/navigation/tests.rs) add a page break to the copied reference fixture. They check a forward jump to page 2 and a reverse jump to the closed chapter, then remove the disposable map and verify that the PDF remains readable. A separate TexLab test uses a Unicode directory and two unsaved buffers. It checks both the suggested label and the UTF-16 definition position without saving either buffer.

To check navigation manually, open PowerShell in the output directory of the successful fixture. Query the source position, then use the page, x, and y values from the first match in the reverse query.

```powershell
$source = (Resolve-Path -LiteralPath 'parts/data.tex').Path
synctex view -i "2:0:$source" -o main.pdf
# Sample coordinates from pdfLaTeX on Windows. Use the values from your build.
synctex edit -o '1:154.247131:189.531387:main.pdf'
```

The reverse query should point to `parts/data.tex`, line 2. On the original installation, a relative path produced `No tag` and the absolute path worked. Keep track of how the engine's filenames map to real files, including mixed path separators on Windows. An unknown column still allows navigation to the line.

## Desktop build behavior

1. **Select the root and profile.** Rust resolves the selected main file from the project catalog. Tool discovery skips relative PATH entries and candidates that resolve inside the workspace. A TeX comment never authorizes a command.
2. **Save and build.** The app saves all edits and verifies the open documents on disk. It invokes latexmk from the main file's directory using a temporary build cache outside the source folder (fresh on cold builds or target/engine changes, reused on warm builds after validating `.fdb_latexmk` dependency fingerprints). External changes after verification can still affect a build.
3. **Restrict execution.** Use [`std::process::Command`](https://doc.rust-lang.org/std/process/struct.Command.html) with a resolved executable and separate arguments. Avoid shells and free-form commands. [`-norc`](https://manpages.debian.org/testing/latexmk/latexmk.1.en.html) skips automatic latexmk configuration files, including the user's files. Disable TeX shell escape and automatic package installation in [MiKTeX](https://docs.miktex.org/manual/miktex-pdftex.html). These settings **do not sandbox the process** or guarantee that an unfamiliar document is safe. Require project trust before running tools, including builds on save.
4. **Supervise the job.** The [supervisor](../apps/desktop/src-tauri/src/build/process.rs) runs probes and compilation on a worker with a shared three-minute deadline. It directs both streams to disk. Canceling stops the process group and waits for exit. Windows uses a Job Object. The editor remains usable during this work.
5. **Publish results and report diagnostics.** The host checks the job ID, exit code, and PDF header. On success, it copies the validated PDF and paired SyncTeX map into an immutable snapshot directory and retains the warm cache for future builds of the same target and engine. On failure or cancellation, it discards the dirty cache while keeping the previous published PDF and SyncTeX snapshot untouched, along with the latest failed attempt's logs. The UI displays up to the last 48 KiB per command as plain text. For failed builds, the host uses the same bounded tail of the engine log to extract file, line, and message records. Use **Export PDF** or **Export previous PDF** to keep a copy before closing the workspace or switching the main document. Export requires a new filename.

## From a TeX error to a source line

TeX resolves relative inputs from the directory containing the main document. The desktop host starts there when matching diagnostic paths, including when the main document is in a subfolder. It accepts a match only for an indexed project source or the open standalone file. A path that escapes the project, an incomplete name, or an unknown file remains plain text. Inspect **Build log** if a diagnostic cannot be located.

The preview uses the last successful job's PDF. A failed or canceled job never replaces it. The viewer reads at most 64 MiB per PDF to bound memory used by the binary transfer. Export is available for larger files. The app does not load annotations or open links from the PDF.

## Remaining test coverage

Run the live integration matrix on an actual TeX Live installation. Record the version, engine, and observable result for each case. Avoid byte-for-byte PDF comparisons when metadata or fonts may vary.
