---
name: texcraft-latex
description: Develop and validate local LaTeX builds in TeXCraft with latexmk, MiKTeX or TeX Live, LaTeX engines, BibTeX or Biber, diagnostics, and SyncTeX. Use for changes to the build process, log parsing, or navigation between source and PDF.
---

# LaTeX builds in TeXCraft

Always use US English (`en-US`) for all work and communication, including fixtures and explanations of diagnostics. Preserve raw tool output. Follow the [project language policy](../../../AGENTS.md#required-language).

See the [build guide](../../../docs/latex.md) for commands and the [fixtures](../../../crates/texcraft-core/tests/fixtures) for reproducible examples.

- Identify the distribution, engine, root document, and working directory. Check that `latexmk -norc -v` starts. MiKTeX may lack Perl even when `latexmk.exe` exists. Distinguish environment issues from document errors.
- Test reviewed project fixtures in clean directories. Respect the user's trust decision before running an external project. Use typed arguments and disable rc files and TeX shell escape by default. Keep the MiKTeX format check in place. Never enable installers or change the global environment to work around a failure.
- For engine changes, check the supported options and the command line printed by latexmk. For bibliography changes, check that the citation resolves on the final pass as well as verifying the PDF. Two passes may be insufficient.
- For diagnostics, retain the original log. Verify the full path, line number, and message with an included file, a drive letter, and spaces. A path fragment after a line break cannot identify a file reliably. When paths change, test navigation and project boundaries.
- For SyncTeX, use the PDF and map from the same build. Check both directions on a page after the first and with zoom applied. Keep the PDF readable when the map is missing.

Run the unit tests and, when the environment supports them, the integration tests in the guide. Report the engine, distribution, and cases actually tested. Flag missing dependencies and distinguish skipped tests from passing ones.
