use super::*;
use crate::session::Session;

#[test]
fn trust_main_and_revision_checks_precede_process_execution() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    fs::write(&path, "Draft").unwrap();
    let mut builds = Builds::default();
    let root = dir.path().to_owned();
    assert!(builds.begin(1, root.clone(), path.clone(), false).is_err());
    for name in ["-rc.tex", "file.bib", "bad&name.tex"] {
        assert!(
            builds
                .begin(1, root.clone(), root.join(name), true)
                .is_err()
        );
    }
    let job = builds.begin(1, root.clone(), path.clone(), true).unwrap();
    assert!(builds.begin(2, root, path.clone(), true).is_err());
    assert!(builds.cancel(2).is_err());
    assert!(!job.canceled.load(Ordering::Acquire));
    builds.cancel(1).unwrap();
    assert!(job.canceled.load(Ordering::Acquire));
    let report = builds
        .finish(
            1,
            Attempt {
                directory: None,
                result: Err(BuildError::Canceled),
                log: String::new(),
            },
        )
        .unwrap();
    assert_eq!(report.status, "canceled");

    let mut session = Session::default();
    let project = session.open_project(None, dir.path()).unwrap();
    assert!(session.start_build(project.id, None, &[], true).is_err());
    session.close_project(project.id).unwrap();
    let id = session.open(None, &path).unwrap().id;
    assert!(session.start_build(id, None, &[(id, 1)], true).is_err());
    assert!(session.start_build(id, None, &[(id, 0)], false).is_err());
    session.builds.idle().unwrap();
    fs::write(&path, "External edit").unwrap();
    assert!(session.start_build(id, None, &[(id, 0)], true).is_err());
    assert_eq!(fs::read(path).unwrap(), b"External edit");
}

#[test]
fn tool_detection_excludes_the_project_and_reports_missing_programs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(
        root.join(format!("pdflatex{}", std::env::consts::EXE_SUFFIX)),
        "",
    )
    .unwrap();
    let mut supervisor = Supervisor {
        directory: &root,
        search: root.as_os_str().into(),
        canceled: &AtomicBool::new(false),
        deadline: Instant::now() + Duration::from_secs(2),
    };
    assert!(
        matches!(supervisor.check_tools(&root), Err(BuildError::Setup(msg)) if msg.contains("MiKTeX"))
    );
    let tools = tempfile::tempdir().unwrap();
    supervisor.search = tools.path().as_os_str().into();
    // These placeholders exercise discovery only. No process may start until all tools resolve.
    for (name, missing) in [
        ("pdflatex", "kpsewhich"),
        ("kpsewhich", "latexmk"),
        ("latexmk", "Perl"),
    ] {
        fs::write(
            tools
                .path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
        assert!(
            matches!(supervisor.check_tools(&root), Err(BuildError::Setup(msg)) if msg.contains(missing))
        );
    }
}

#[test]
fn log_display_is_bounded_and_raw_bytes_are_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("console.txt");
    let mut raw = vec![b'a'; 128 * 1024];
    raw.extend_from_slice(b"\xffLast line\n");
    fs::write(&path, &raw).unwrap();
    let tail = read_tail(&path).unwrap();
    assert!(tail.len() < 50 * 1024);
    assert!(tail.ends_with("Last line\n"));
    assert_eq!(fs::read(path).unwrap(), raw);
}

#[test]
fn expired_deadline_stops_before_spawning() {
    let dir = tempfile::tempdir().unwrap();
    let supervisor = Supervisor {
        directory: dir.path(),
        search: std::ffi::OsString::new(),
        canceled: &AtomicBool::new(false),
        deadline: Instant::now(),
    };
    let command = Command::new(dir.path().join("unavailable"));
    let result = supervisor.run(command, dir.path(), &dir.path().join("test.log"));
    assert!(matches!(result, Err(BuildError::Failed(msg)) if msg.contains("timed out")));
}

#[test]
#[ignore = "requires MiKTeX, latexmk and Perl"]
fn build_keeps_the_last_pdf_after_document_errors_and_cancellation() {
    let dir = tempfile::Builder::new()
        .prefix("TexCraft project ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/references");
    let main = root.join("main.tex");
    fs::create_dir(root.join("parts")).unwrap();
    for file in ["main.tex", "parts/data.tex"] {
        fs::copy(source.join(file), root.join(file)).unwrap();
    }
    fs::write(root.join("main.pdf"), "Existing PDF").unwrap();
    let mut builds = Builds::default();
    let job = builds.begin(1, root.clone(), main.clone(), true).unwrap();
    let result = builds.finish(1, job.run(|_| {})).unwrap();
    assert_eq!(result.status, "success", "{result:?}");
    let out = builds.output(1).unwrap();
    assert!(out.pdf.with_extension("synctex.gz").exists());
    assert!(!root.join("main.log").exists());
    let export = root.join("Export.pdf");
    out.export(&export).unwrap();
    assert!(fs::read(&export).unwrap().starts_with(b"%PDF-"));
    assert!(out.export(&root.join("main.pdf")).is_err());
    assert_eq!(fs::read(root.join("main.pdf")).unwrap(), b"Existing PDF");
    fs::write(
        root.join("parts/data.tex"),
        "\\section{Data}\n\\TexCraftUndefined\n",
    )
    .unwrap();
    let job = builds.begin(2, root.clone(), main.clone(), false).unwrap();
    let result = builds.finish(2, job.run(|_| {})).unwrap();
    assert_eq!(result.status, "failed", "{result:?}");
    assert!(
        result.message.contains("data.tex") && result.message.contains("line 2"),
        "{result:?}"
    );
    assert_eq!(result.pdf_id, Some(1));

    let job = builds.begin(3, root, main, false).unwrap();
    let attempt = job.run(|progress| {
        if progress.phase == "compiling" {
            let canceled = job.canceled.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                canceled.store(true, Ordering::Release);
            });
        }
    });
    let result = builds.finish(3, attempt).unwrap();
    assert_eq!(result.status, "canceled", "{result:?}");
    assert_eq!(result.pdf_id, Some(1));
}
