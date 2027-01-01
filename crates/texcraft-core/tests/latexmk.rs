//! Opt-in tests for local TeX installations. Only run our fixed, trusted samples.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use texcraft_core::{Distribution, Engine, file_diagnostics, latexmk_options};

fn compile(sample: &str, main: &str, parts: &[&str], expect_success: bool) -> (PathBuf, String) {
    let program = std::env::var("TEXCRAFT_TEST_ENGINE").unwrap_or_else(|_| "pdflatex".into());
    let (engine, format_engine) = match program.as_str() {
        "pdflatex" => (Engine::PdfLaTeX, "pdftex"),
        "xelatex" => (Engine::XeLaTeX, "xetex"),
        "lualatex" => (Engine::LuaLaTeX, "luahbtex"),
        _ => panic!("TEXCRAFT_TEST_ENGINE must be pdflatex, xelatex or lualatex"),
    };
    let version = Command::new(&program)
        .arg("--version")
        .output()
        .unwrap_or_else(|err| panic!("Cannot start {program}: {err}"));
    assert!(version.status.success(), "{program} --version failed");
    let version = String::from_utf8_lossy(&version.stdout);
    let distribution = if version.contains("MiKTeX") {
        // MiKTeX's separate first-use format builder may enable its own installer.
        // Query without --must-exist and stop before triggering that builder.
        let format = Command::new("kpsewhich")
            .arg(format!("--engine={format_engine}"))
            .arg(format!("{program}.fmt"))
            .output()
            .expect("kpsewhich must be on PATH");
        assert!(
            format.status.success() && !format.stdout.is_empty(),
            "Prepare {program}.fmt in MiKTeX before running this test"
        );
        Distribution::MiKTeX
    } else if version.contains("TeX Live") {
        Distribution::TeXLive
    } else {
        panic!("Unrecognized TeX distribution: {version}");
    };

    // A clean directory per test prevents an old PDF or .aux from masking a failure.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("tests/fixtures").join(sample);
    let output = root.join("../../target/texcraft-tests");
    fs::create_dir_all(&output).unwrap();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let work = output.join(format!(
        "project with spaces and a long directory name {program} {sample} {stamp}"
    ));
    fs::create_dir(&work).unwrap();
    fs::copy(source.join(main), work.join("main.tex")).unwrap();
    for part in parts {
        fs::create_dir_all(work.join(part).parent().unwrap()).unwrap();
        fs::copy(source.join(part), work.join(part)).unwrap();
    }

    let result = Command::new("latexmk")
        .current_dir(&work)
        .args(latexmk_options(distribution, engine))
        .arg("main.tex")
        .stdin(Stdio::null())
        .output()
        .expect("latexmk must be on PATH");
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
