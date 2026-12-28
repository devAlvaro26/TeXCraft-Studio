//! Opt-in tests for local TeX installations. Only run our fixed, trusted samples.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use texcraft_core::{Distribution, Engine, file_diagnostics, latexmk_options};

fn compile(sample: &str, part: &str, expect_success: bool) -> (PathBuf, String) {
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
    fs::create_dir(work.join("parts")).unwrap();
    for file in ["main.tex", part] {
        fs::copy(source.join(file), work.join(file)).unwrap();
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
    let (work, log) = compile("references", "parts/data.tex", true);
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
    let (work, log) = compile("error", "parts/broken.tex", false);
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
