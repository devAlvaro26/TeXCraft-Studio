# Local LaTeX builds

## What the core does today

[The Rust core](../crates/texcraft-core/src/latexmk.rs) selects `latexmk` options for each distribution and engine. [The log parser](../crates/texcraft-core/src/diagnostics.rs) recognizes `file:line: message` records, preserves the colon in a Windows drive letter, and returns a positive line number. It tries to reconstruct paths wrapped at 79 or 80 bytes, the widths observed in MiKTeX. This heuristic may require checking the original log for other widths, encodings, or multiline messages. Only the [opt-in integration tests](../crates/texcraft-core/tests/latexmk.rs) currently run TeX.

| Tool | Purpose |
| --- | --- |
| MiKTeX or TeX Live | Provide local engines, formats, and packages |
| pdfLaTeX | Serve as the baseline engine for conventional articles |
| XeLaTeX and LuaLaTeX | Support projects with specific font and Unicode requirements |
| [latexmk](https://ctan.org/pkg/latexmk) and Perl | Coordinate build passes and auxiliary tools based on document dependencies |
| BibTeX or Biber | Process the project's bibliography |
| [SyncTeX](https://manpages.debian.org/testing/texlive-binaries/synctex.1.en.html) | Map source locations to PDF positions and back |

Both fixtures passed with pdfLaTeX, XeLaTeX, and LuaLaTeX on **Windows with MiKTeX 26.5 and latexmk 4.90**. Rust tests also cover argument selection for TeX Live. Running the full test matrix on an actual TeX Live installation is still pending.

## Run the tests on Windows

Check which programs PowerShell resolves. The latexmk executable can be present but fail to start if its [script interpreter is missing](https://miktex.org/kb/fix-script-engine-not-found).

```powershell
Get-Command pdflatex, latexmk, synctex, perl -ErrorAction SilentlyContinue
pdflatex --version
latexmk -norc -v
```

On the development machine, MiKTeX could not find Perl on the usual `PATH`. The Perl installation bundled with Git for Windows ran the tests successfully. The following block uses it temporarily and restores the original environment when finished. If Perl already works, just run the Cargo command.

```powershell
$previousPath = $env:Path
try {
    if (-not (Get-Command perl -ErrorAction SilentlyContinue)) {
        $gitTools = Join-Path $env:ProgramFiles 'Git\usr\bin'
        if (Test-Path -LiteralPath (Join-Path $gitTools 'perl.exe')) {
            $env:Path += ";$gitTools"
        }
    }
    latexmk -norc -v
    if ($LASTEXITCODE -ne 0) { throw 'Check your latexmk and Perl installations.' }
    cargo test --locked --test latexmk -- --ignored --test-threads=1
    if ($LASTEXITCODE -ne 0) { throw 'The TeX integration tests failed.' }
} finally {
    $env:Path = $previousPath
}
```

This workaround depends on the local Git installation. The distributed app should detect a working Perl installation in the user's environment and explain how to fix a missing dependency. Avoid hardcoded Git paths and changes to the global environment.

The default engine is `pdflatex`. To test another engine, set `$env:TEXCRAFT_TEST_ENGINE = 'xelatex'` or `$env:TEXCRAFT_TEST_ENGINE = 'lualatex'` before running the block. Afterward, use `$env:TEXCRAFT_TEST_ENGINE = $null` to restore the default.

**First use of MiKTeX.** Before starting latexmk, the tests run `kpsewhich` to check whether the engine format already exists. For LuaLaTeX, the command is `kpsewhich --engine=luahbtex lualatex.fmt`. If the format is missing, the test stops. MiKTeX's format builder can enable its own installer even when the engine receives `-disable-installer`. During the initial LuaLaTeX validation, this caused an automatic installation of `lua-uni-algos`. Keep this check in the future desktop adapter and separate environment setup from routine builds. Engine options alone cannot guarantee offline operation.

## What the fixtures verify

Each test copies only its fixture files to a new directory with a long name and spaces under `target/texcraft-tests/`. The results remain there for inspection.

- **`references`** includes another file and contains a forward reference. The test checks the PDF header, the label in the auxiliary file, the absence of unresolved reference warnings in the final log, and the compressed SyncTeX map.
- **`error`** includes an undefined command. The test expects a failure exit code and checks that the log identifies the actual file `parts/broken.tex`, line 2, and the expected message. Comparing the complete path catches truncated paths that still end in the right filename.

To check navigation manually, open PowerShell in the output directory of the successful fixture. Query the source position, then use the page, x, and y values from the first match in the reverse query.

```powershell
$source = (Resolve-Path -LiteralPath 'parts/data.tex').Path
synctex view -i "2:0:$source" -o main.pdf
# Sample coordinates from pdfLaTeX on Windows. Use the values from your build.
synctex edit -o '1:154.247131:189.531387:main.pdf'
```

The reverse query should point to `parts/data.tex`, line 2. On the original installation, a relative path produced `No tag` and the absolute path worked. Keep track of how the engine's filenames map to real files, including mixed path separators on Windows. An unknown column still allows navigation to the line.

## From test fixtures to desktop builds

1. **Select the root and profile.** Start with an explicit project folder and main file. Check that the document belongs to the project and prevent filenames from being treated as options. Resolve trusted tools outside the open folder. A TeX comment never authorizes a command.
2. **Save and build.** Confirm the revisions on disk, use the main file's directory as the working directory, and preserve subfolders. Test separate output directories before introducing a cache, especially with `\include`, bibliographies, and auxiliary files. Keep the last valid PDF where the engine cannot overwrite it.
3. **Restrict execution.** Use [`std::process::Command`](https://doc.rust-lang.org/std/process/struct.Command.html) with a resolved executable and separate arguments. Avoid shells and free-form commands. [`-norc`](https://manpages.debian.org/testing/latexmk/latexmk.1.en.html) skips automatic latexmk configuration files, including the user's files. Disable TeX shell escape and automatic package installation in [MiKTeX](https://docs.miktex.org/manual/miktex-pdftex.html). These settings **do not sandbox the process** or guarantee that an unfamiliar document is safe. Require project trust before running tools, including builds on save.
4. **Supervise the job.** Read both output streams without blocking the UI. Limit runtime and log memory, cancel the process tree, and wait for it to exit. Evaluate Job Objects on Windows. Test cancellation while an auxiliary tool runs. The controlled H0 fixtures run synchronously and do not implement this supervisor.
5. **Publish results and report diagnostics.** Check the exit code, confirm that the job is current, and validate the new PDF. Keep the complete log on disk during the session. Diagnostics from the latest attempt and the last valid PDF may refer to different revisions. If SyncTeX is missing, keep the preview available and explain why navigation is disabled.

## Remaining test coverage

Add cases as features become available. Cover a project with `\include`, images, and accented paths, a traditional BibTeX citation, a `biblatex` citation with Biber, a missing font, and a missing package. Test XeLaTeX and LuaLaTeX on both distributions. Record the version, engine, and observable result for each case. Avoid byte-for-byte PDF comparisons when metadata or fonts may vary.
