//! Opt-in tests for local TeX installations. Only run our fixed, trusted samples.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use texcraft_core::{
    Distribution, Engine, file_diagnostics, invalidate_fdb_dependencies, latexmk_env,
    latexmk_options, latexmk_rule_runs,
};

fn selected_engine() -> Engine {
    let program = std::env::var("TEXCRAFT_TEST_ENGINE").unwrap_or_else(|_| "pdflatex".into());
    Engine::from_program(&program)
        .unwrap_or_else(|| panic!("TEXCRAFT_TEST_ENGINE must be pdflatex, xelatex or lualatex"))
}

fn detect_distribution(engine: Engine) -> Distribution {
    let program = engine.program();
    let version = Command::new(program)
        .arg("--version")
        .output()
        .unwrap_or_else(|err| panic!("Cannot start {program}: {err}"));
    assert!(version.status.success(), "{program} --version failed");
    let version = String::from_utf8_lossy(&version.stdout);
    let distribution = Distribution::detect(&version)
        .unwrap_or_else(|| panic!("Unrecognized TeX distribution: {version}"));
    // MiKTeX's separate first-use format builder may enable its own installer.
    // Query without --must-exist and stop before triggering that builder.
    let format = Command::new("kpsewhich")
        .arg(format!("--engine={}", engine.format_engine()))
        .arg(engine.format_file())
        .output()
        .expect("kpsewhich must be on PATH");
    assert!(
        format.status.success() && !format.stdout.is_empty(),
        "Prepare {} in {} before running this test",
        engine.format_file(),
        distribution.label()
    );
    distribution
}

fn run_in_work_dir(
    engine: Engine,
    label: &str,
    files: &[(&str, Vec<u8>)],
    expect_success: bool,
) -> (PathBuf, String) {
    let distribution = detect_distribution(engine);
    let program = engine.program();

    // A clean directory per test prevents an old PDF or .aux from masking a failure.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = root.join("../../target/texcraft-tests");
    fs::create_dir_all(&output).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work = output.join(format!(
        "project with spaces and a long directory name {program} {label} {stamp}"
    ));
    fs::create_dir(&work).unwrap();
    for (relative, contents) in files {
        let dest = work.join(relative);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&dest, contents).unwrap();
    }

    let mut command = Command::new("latexmk");
    command
        .current_dir(&work)
        .args(latexmk_options(distribution, engine))
        .arg("main.tex")
        .stdin(Stdio::null());
    for (key, value) in latexmk_env(distribution) {
        command.env(key, value);
    }
    let result = command.output().expect("latexmk must be on PATH");
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(
        result.status.success(),
        expect_success,
        "{stdout}\n{stderr}"
    );
    let log = fs::read(work.join("main.log"))
        .unwrap_or_else(|e| panic!("No TeX log: {e}\n{stdout}\n{stderr}"));
    (work, String::from_utf8_lossy(&log).into_owned())
}

fn compile(sample: &str, main: &str, parts: &[&str], expect_success: bool) -> (PathBuf, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("tests/fixtures").join(sample);
    let mut files = vec![("main.tex", fs::read(source.join(main)).unwrap())];
    for &part in parts {
        files.push((part, fs::read(source.join(part)).unwrap()));
    }
    run_in_work_dir(selected_engine(), sample, &files, expect_success)
}

#[test]
#[ignore = "requires latexmk, Perl and a local TeX distribution"]
fn resolves_cross_references_and_writes_synctex() {
    let (work, log) = compile("references", "main.tex", &["parts/data.tex"], true);
    let pdf = fs::read(work.join("main.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(work.join("main.synctex.gz").metadata().unwrap().len() > 0);
    assert!(!log.contains("undefined references"), "{log}");
    assert!(
        !log.contains("Rerun to get cross-references right"),
        "{log}"
    );
    let aux = fs::read_to_string(work.join("main.aux")).unwrap();
    assert!(aux.contains(r"\newlabel{sec:data}"));
}

#[test]
#[ignore = "requires latexmk, Perl and a local TeX distribution"]
fn locates_an_error_in_an_included_file() {
    let (work, log) = compile("error", "main.tex", &["parts/broken.tex"], false);
    let expected = work.join("parts/broken.tex").canonicalize().unwrap();
    assert!(
        file_diagnostics(&log).iter().any(|diag| {
            work.join(&diag.file)
                .canonicalize()
                .is_ok_and(|path| path == expected)
                && diag.line.get() == 2
                && diag.message.contains("Undefined control sequence")
        }),
        "{log}"
    );
}

fn pdf_text(work: &Path) -> String {
    let text = Command::new("pdftotext")
        .current_dir(work)
        .args(["main.pdf", "-"])
        .output()
        .expect("Install pdftotext to verify the compiled PDF");
    assert!(text.status.success(), "{text:?}");
    String::from_utf8_lossy(&text.stdout).into_owned()
}

fn check_citation(main: &str, entry: &str) -> String {
    let (work, log) = compile("citations", main, &["sources/library.bib"], true);
    let bibliography = fs::read_to_string(work.join("main.bbl")).unwrap();
    assert!(bibliography.contains(entry), "{bibliography}");
    for warning in [
        "LaTeX Warning: Citation",
        "undefined references",
        "Please (re)run Biber",
        "Please rerun LaTeX",
        "Rerun to get cross-references right",
    ] {
        assert!(!log.contains(warning), "{log}");
    }
    assert!(work.join("main.synctex.gz").metadata().unwrap().len() > 0);
    let text = pdf_text(&work);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains("paper [1]."), "{text}");
    assert!(text.contains("Menabrea") && text.contains("1843"), "{text}");
    fs::read_to_string(work.join("main.aux")).unwrap()
}

#[test]
#[ignore = "requires latexmk, BibTeX, plain.bst and pdftotext"]
fn resolves_bibtex_citation_on_the_final_pass() {
    let aux = check_citation("main.tex", r"\bibitem{menabrea1843}");
    assert!(aux.contains(r"\bibcite{menabrea1843}{1}"), "{aux}");
}

#[test]
#[ignore = "requires latexmk, biblatex, Biber and pdftotext"]
fn resolves_biber_citation_on_the_final_pass() {
    let aux = check_citation("biber.tex", r"\entry{menabrea1843}{article}");
    assert!(aux.contains(r"\abx@aux@cite{0}{menabrea1843}"), "{aux}");
}

#[test]
#[ignore = "requires latexmk, graphicx, makeidx, MakeIndex, pdftotext and pdfimages"]
fn illustrated_chapter_resolves_figure_and_index_pages() {
    let (work, log) = compile(
        "illustrated",
        "main.tex",
        &["chapters/signal.tex", "figures/wave.png"],
        true,
    );
    assert!(!log.contains("undefined references"), "{log}");
    assert!(
        !log.contains("Rerun to get cross-references right"),
        "{log}"
    );
    assert!(work.join("main.synctex.gz").metadata().unwrap().len() > 0);

    let text = pdf_text(&work);
    let pages: Vec<_> = text
        .trim_end()
        .split('\x0c')
        .map(|page| page.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(pages.len(), 3, "{text}");
    assert!(pages[0].contains("Figure 1.1 on page 2"), "{text}");
    assert!(
        pages[1].contains("Figure 1.1: Samples of a sine wave"),
        "{text}"
    );
    assert!(
        pages[2].contains("Index amplitude, 2 sampling, 1, 2"),
        "{text}"
    );

    // A caption can survive even if the image is replaced with a draft box.
    let images = Command::new("pdfimages")
        .current_dir(&work)
        .args(["-list", "main.pdf"])
        .output()
        .expect("Install pdfimages to verify the embedded plot");
    assert!(images.status.success(), "{images:?}");
    let list = String::from_utf8_lossy(&images.stdout);
    assert!(
        list.lines().any(|row| matches!(
            row.split_whitespace().collect::<Vec<_>>().as_slice(),
            ["2", _, "image", "960", "400", ..]
        )),
        "{list}"
    );
}

fn pdf_fonts(work: &Path) -> String {
    let fonts = Command::new("pdffonts")
        .current_dir(work)
        .arg("main.pdf")
        .output()
        .expect("Install pdffonts to verify embedded PDF fonts");
    assert!(fonts.status.success(), "{fonts:?}");
    String::from_utf8_lossy(&fonts.stdout).into_owned()
}

#[test]
#[ignore = "requires latexmk, lmodern or fontspec, pdftotext and pdffonts"]
fn engine_specific_fonts_embed_expected_typefaces_and_synctex() {
    let engine = selected_engine();
    let main = match engine {
        Engine::PdfLaTeX => "pdflatex.tex",
        Engine::XeLaTeX | Engine::LuaLaTeX => "unicode.tex",
    };
    let (work, _log) = compile("fonts", main, &["sections/specimen.tex"], true);
    assert!(work.join("main.synctex.gz").metadata().unwrap().len() > 0);

    let text = pdf_text(&work);
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(normalized.contains("Typeface specimen"), "{text}");
    assert!(
        normalized.contains("Résumé:")
            && normalized.contains("Sans-serif caption")
            && normalized.contains("mono_code"),
        "{text}"
    );

    let fonts = pdf_fonts(&work);
    for family in ["LMRoman10-Regular", "LMSans10-Regular", "LMMono10-Regular"] {
        assert!(fonts.contains(family), "{fonts}");
    }
    match engine {
        Engine::PdfLaTeX => assert!(fonts.contains("Type 1"), "{fonts}"),
        Engine::XeLaTeX | Engine::LuaLaTeX => {
            assert!(fonts.contains("CID Type 0C"), "{fonts}");
            assert!(fonts.contains("LMRoman10-Bold"), "{fonts}");
        }
    }
}

#[test]
#[ignore = "requires latexmk, Perl and a local TeX distribution"]
fn missing_package_and_font_fail_without_installing_dependencies() {
    let engine = selected_engine();

    let (pkg_work, pkg_log) = run_in_work_dir(
        engine,
        "missing-package",
        &[(
            "main.tex",
            b"\\documentclass{article}\n\\usepackage{texcraftmissingpkg}\n\\begin{document}\nMissing.\n\\end{document}\n"
                .to_vec(),
        )],
        false,
    );
    let expected_pkg = pkg_work.join("main.tex").canonicalize().unwrap();
    assert!(
        file_diagnostics(&pkg_log).iter().any(|diag| {
            pkg_work
                .join(&diag.file)
                .canonicalize()
                .is_ok_and(|path| path == expected_pkg)
                && diag.message.contains("texcraftmissingpkg.sty")
        }),
        "{pkg_log}"
    );

    let (font_source, expected_error): (&[u8], &str) = match engine {
        Engine::PdfLaTeX => (
            b"\\documentclass{article}\n\\font\\missing=texcraftmissingfont at 10pt\n\\begin{document}\n\\missing Hi\n\\end{document}\n",
            "Metric (TFM) file not found",
        ),
        Engine::XeLaTeX | Engine::LuaLaTeX => (
            b"\\documentclass{article}\n\\usepackage{fontspec}\n\\setmainfont{TeXCraftMissingFont}\n\\begin{document}\nHi\n\\end{document}\n",
            "TeXCraftMissingFont",
        ),
    };
    let (font_work, font_log) = run_in_work_dir(
        engine,
        "missing-font",
        &[("main.tex", font_source.to_vec())],
        false,
    );
    let expected_font = font_work.join("main.tex").canonicalize().unwrap();
    assert!(
        file_diagnostics(&font_log).iter().any(|diag| {
            font_work
                .join(&diag.file)
                .canonicalize()
                .is_ok_and(|path| path == expected_font)
                && diag.message.contains(expected_error)
        }),
        "{font_log}"
    );

    if engine == Engine::PdfLaTeX {
        let (_work, incompat_log) =
            compile("fonts", "unicode.tex", &["sections/specimen.tex"], false);
        assert!(
            file_diagnostics(&incompat_log).iter().any(|diag| {
                diag.message
                    .contains("fontspec package requires either XeTeX or LuaTeX")
            }),
            "{incompat_log}"
        );
    }
}

#[test]
#[ignore = "requires latexmk, Perl, pdftotext and a local TeX distribution"]
fn incremental_warm_build_reuses_cache_and_invalidates_changed_dependencies() {
    let engine = selected_engine();
    let distribution = detect_distribution(engine);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = root.join("../../target/texcraft-tests");
    fs::create_dir_all(&output).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work = output.join(format!("incremental {} {stamp}", engine.program()));
    let src = work.join("src");
    let cache = work.join("cache");
    fs::create_dir_all(src.join("parts")).unwrap();
    fs::create_dir_all(&cache).unwrap();

    fs::write(
        src.join("main.tex"),
        "\\documentclass{article}\n\\usepackage{custom}\n\\begin{document}\nSection~\\ref{sec:data}.\n\\input{parts/data}\n\\end{document}\n",
    )
    .unwrap();
    let chapter = src.join("parts/data.tex");
    let initial_chapter = "\\section{Data}\\label{sec:data}\nValue is AAA1 and \\CustomTag.\n";
    fs::write(&chapter, initial_chapter).unwrap();
    let style = src.join("custom.sty");
    let initial_style = "\\ProvidesPackage{custom}\n\\newcommand{\\CustomTag}{TAG1}\n";
    fs::write(&style, initial_style).unwrap();

    let run = || {
        let mut command = Command::new("latexmk");
        command
            .current_dir(&src)
            .args(latexmk_options(distribution, engine))
            .arg(format!(
                "-outdir={}",
                cache.display().to_string().replace('\\', "/")
            ))
            .arg("main.tex")
            .stdin(Stdio::null());
        for (key, value) in latexmk_env(distribution) {
            command.env(key, value);
        }
        let result = command.output().expect("latexmk must be on PATH");
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(result.status.success(), "{combined}");
        latexmk_rule_runs(&combined)
    };

    let cold_runs = run();
    assert!(cold_runs >= 2, "expected multiple cold passes: {cold_runs}");
    let cold_text = pdf_text(&cache);
    assert!(
        cold_text.contains("AAA1") && cold_text.contains("TAG1"),
        "{cold_text}"
    );
    assert!(cache.join("main.synctex.gz").metadata().unwrap().len() > 0);

    // Unchanged warm build skips all engine passes.
    assert_eq!(run(), 0);

    // Same-length, same-mtime edit requires invalidating the changed entry in .fdb_latexmk.
    let chapter_mtime = fs::metadata(&chapter).unwrap().modified().unwrap();
    fs::write(&chapter, initial_chapter.replace("AAA1", "BBB2")).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&chapter)
        .unwrap()
        .set_modified(chapter_mtime)
        .unwrap();
    let fdb_path = cache.join("main.fdb_latexmk");
    let fdb = fs::read_to_string(&fdb_path).unwrap();
    fs::write(
        &fdb_path,
        invalidate_fdb_dependencies(&fdb, &["parts/data.tex", "./parts/data.tex"]),
    )
    .unwrap();
    let warm_runs = run();
    assert!(
        warm_runs >= 1 && warm_runs < cold_runs,
        "expected warm build ({warm_runs}) to run fewer rules than cold ({cold_runs})"
    );
    let warm_text = pdf_text(&cache);
    assert!(warm_text.contains("BBB2"), "{warm_text}");

    // Local .sty edit with identical byte size and mtime also invalidates cleanly.
    let style_mtime = fs::metadata(&style).unwrap().modified().unwrap();
    fs::write(&style, initial_style.replace("TAG1", "TAG2")).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&style)
        .unwrap()
        .set_modified(style_mtime)
        .unwrap();
    let fdb = fs::read_to_string(&fdb_path).unwrap();
    fs::write(
        &fdb_path,
        invalidate_fdb_dependencies(&fdb, &["custom.sty", "./custom.sty"]),
    )
    .unwrap();
    let sty_runs = run();
    assert!(sty_runs >= 1, "expected style edit to recompile");
    let sty_text = pdf_text(&cache);
    assert!(sty_text.contains("TAG2"), "{sty_text}");
}
