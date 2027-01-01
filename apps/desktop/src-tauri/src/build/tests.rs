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
            &job,
            Attempt {
                directory: None,
                result: Ok(Compiled {
                    pdf: job.main.with_extension("pdf"),
                    warnings: BuildWarnings {
                        unresolved_citation: Some("example".into()),
                        rejected_index_entries: 1,
                    },
                }),
                log: String::new(),
            },
            None,
        )
        .unwrap();
    assert_eq!(report.status, "canceled");
    assert_eq!(report.warnings.rejected_index_entries, 0);
    assert_eq!(report.warnings.unresolved_citation, None);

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
fn citation_summary_is_bounded_and_independent_of_the_console_tail() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("main.log");
    let key = "é".repeat(90);
    let warning = format!("LaTeX Warning: Citation '{key}' on page 2 undefined on input line 3.");
    fs::write(dir.path().join("console.txt"), &warning).unwrap();
    assert_eq!(first_unresolved_citation(&log), None);
    fs::write(&log, "Output written on main.pdf").unwrap();
    assert_eq!(first_unresolved_citation(&log), None);
    fs::write(&log, format!("{warning}\r\n{}", "x".repeat(64 * 1024))).unwrap();
    assert_eq!(
        first_unresolved_citation(&log),
        Some(format!("{}…", "é".repeat(80)))
    );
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
fn preview_requires_the_retained_id_and_a_readable_bounded_pdf() {
    let mut builds = Builds::default();
    let root = tempfile::tempdir().unwrap();
    for id in 1..=2 {
        let job = builds
            .begin(
                id,
                root.path().to_owned(),
                root.path().join("main.tex"),
                true,
            )
            .unwrap();
        if id == 2 {
            builds.invalidate();
        }
        let directory = tempfile::tempdir().unwrap();
        let pdf = directory.path().join("main.pdf");
        fs::write(&pdf, b"%PDF-1.7").unwrap();
        let report = builds
            .finish(
                &job,
                Attempt {
                    directory: Some(directory),
                    result: Ok(Compiled {
                        pdf,
                        warnings: BuildWarnings {
                            unresolved_citation: (id == 1).then(|| "example".into()),
                            rejected_index_entries: id - 1,
                        },
                    }),
                    log: String::new(),
                },
                None,
            )
            .unwrap();
        let json = serde_json::to_value(report).unwrap();
        let expected = serde_json::json!((id == 1).then_some("example"));
        assert_eq!(json.get("unresolvedCitation"), Some(&expected));
        assert_eq!(json["rejectedIndexEntries"], id - 1);
        assert_eq!(builds.current_output(id).is_ok(), id == 1);
        assert_eq!(builds.output(id).unwrap().preview().unwrap(), b"%PDF-1.7");
    }
    assert!(builds.output(1).is_err());
    let out = builds.output(2).unwrap();
    fs::write(&out.pdf, b"wrong type").unwrap();
    assert!(out.preview().is_err());
    File::create(&out.pdf)
        .unwrap()
        .set_len(64 * 1024 * 1024 + 1)
        .unwrap();
    assert!(out.preview().is_err());
    builds.reset(false);
    assert!(builds.output(2).is_err());
}

#[test]
#[ignore = "requires MiKTeX, latexmk and Perl"]
fn build_keeps_the_last_pdf_after_document_errors_and_cancellation() {
    let dir = tempfile::Builder::new()
        .prefix("TeXCraft project ")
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
    let (project, _) = Project::scan(10, &root).unwrap();
    let job = builds.begin(1, root.clone(), main.clone(), true).unwrap();
    let result = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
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
        "\\section{Data}\n\\TeXCraftUndefined\n",
    )
    .unwrap();
    let job = builds.begin(2, root.clone(), main.clone(), false).unwrap();
    let result = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(result.status, "failed", "{result:?}");
    let error = &result.diagnostics[0];
    assert_eq!(error.line, 2);
    assert!(error.message.contains("Undefined control sequence"));
    assert_eq!(
        error.target,
        Some(diagnostic::Target::Project {
            entry: project.entry_for(&root.join("parts/data.tex")).unwrap()
        }),
        "{result:?}"
    );
    assert_eq!(
        builds.output(1).unwrap().preview().unwrap(),
        fs::read(&export).unwrap()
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
    let result = builds.finish(&job, attempt, Some(&project)).unwrap();
    assert_eq!(result.status, "canceled", "{result:?}");
    assert_eq!(result.pdf_id, Some(1));
}

fn check_bibliography(filename: &str) {
    let dir = tempfile::Builder::new()
        .prefix("Computing history ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/citations");
    let main = root.join(filename);
    fs::copy(source.join(filename), &main).unwrap();
    fs::create_dir(root.join("sources")).unwrap();
    let library = root.join("sources/library.bib");
    let entries = fs::read_to_string(source.join("sources/library.bib")).unwrap();
    let mut builds = Builds::default();
    for (id, database, expected) in [
        (
            1,
            entries.replace("menabrea1843", "different"),
            Some("menabrea1843"),
        ),
        (2, entries, None),
    ] {
        fs::write(&library, &database).unwrap();
        let job = builds
            .begin(id, root.clone(), main.clone(), id == 1)
            .unwrap();
        let result = builds.finish(&job, job.run(|_| {}), None).unwrap();
        assert_eq!(result.status, "success", "{result:?}");
        assert_eq!(result.pdf_id, Some(id));
        assert_eq!(result.warnings.unresolved_citation.as_deref(), expected);
        let out = builds.current_output(id).unwrap();
        assert!(out.preview().unwrap().starts_with(b"%PDF-"));
        assert!(out.pdf.with_extension("synctex.gz").exists());
        let bbl = fs::read_to_string(out.pdf.with_extension("bbl")).unwrap();
        assert_eq!(bbl.contains("Menabrea"), expected.is_none());
        assert_eq!(fs::read_to_string(&library).unwrap(), database);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
    }
}

#[test]
#[ignore = "requires MiKTeX, latexmk, Perl and BibTeX"]
fn bibtex_warns_about_a_missing_entry_until_the_database_is_fixed() {
    check_bibliography("main.tex");
}

#[test]
#[ignore = "requires MiKTeX, latexmk, Perl, biblatex and Biber"]
fn biber_warns_about_a_missing_entry_until_the_database_is_fixed() {
    check_bibliography("biber.tex");
}

#[test]
#[ignore = "requires MiKTeX, latexmk, Perl, graphicx, makeidx and MakeIndex"]
fn illustrated_build_isolates_outputs_and_reports_rejected_index_entries() {
    let dir = tempfile::Builder::new()
        .prefix("Résumé notes ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/illustrated");
    let main = root.join("main.tex");
    let chapter = root.join("chapters/signal.tex");
    let image = root.join("figures/wave.png");
    fs::create_dir(root.join("chapters")).unwrap();
    fs::create_dir(root.join("figures")).unwrap();
    fs::copy(sample.join("main.tex"), &main).unwrap();
    fs::copy(sample.join("figures/wave.png"), &image).unwrap();
    let original = fs::read_to_string(sample.join("chapters/signal.tex")).unwrap();
    fs::write(&chapter, &original).unwrap();
    // Protect files left by another editor, including nested auxiliary files.
    let existing = ["main.pdf", "main.ind", "main.idx", "chapters/signal.aux"];
    for file in existing {
        fs::write(root.join(file), "Existing file").unwrap();
    }
    let (project, _) = Project::scan(10, &root).unwrap();
    let mut builds = Builds::default();
    let mut compile = |id, text: &str| {
        fs::write(&chapter, text).unwrap();
        let job = builds
            .begin(id, root.clone(), main.clone(), id == 1)
            .unwrap();
        let report = builds
            .finish(&job, job.run(|_| {}), Some(&project))
            .unwrap();
        for file in existing {
            assert_eq!(fs::read(root.join(file)).unwrap(), b"Existing file");
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 6);
        assert_eq!(fs::read_dir(root.join("chapters")).unwrap().count(), 2);
        assert_eq!(fs::read_dir(root.join("figures")).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(&chapter).unwrap(), text);
        assert_eq!(
            fs::read(&main).unwrap(),
            fs::read(sample.join("main.tex")).unwrap()
        );
        assert_eq!(
            fs::read(&image).unwrap(),
            fs::read(sample.join("figures/wave.png")).unwrap()
        );
        report
    };

    let rejected = compile(
        1,
        &original.replace("index{amplitude}", "index{signal!wave!amplitude!unit}"),
    );
    assert_eq!(rejected.status, "success", "{rejected:?}");
    assert_eq!(rejected.pdf_id, Some(1));
    assert_eq!(
        serde_json::to_value(&rejected).unwrap()["rejectedIndexEntries"],
        1
    );
    assert!(rejected.log.contains("!! Input index error"));
    let repaired = compile(2, &original);
    assert_eq!(repaired.status, "success", "{repaired:?}");
    assert_eq!(
        serde_json::to_value(&repaired).unwrap()["rejectedIndexEntries"],
        0
    );
    let missing = compile(3, &original.replace("wave.png", "absent.png"));
    assert_eq!(missing.status, "failed", "{missing:?}");
    assert_eq!(missing.pdf_id, Some(2));
    let error = &missing.diagnostics[0];
    assert!(error.message.contains("absent.png"), "{error:?}");
    assert_eq!(error.line, 7);
    assert_eq!(
        error.target,
        Some(Target::Project {
            entry: project.entry_for(&chapter).unwrap()
        })
    );

    let output = builds.output(2).unwrap();
    assert!(output.preview().unwrap().starts_with(b"%PDF-"));
    let out = output.pdf.parent().unwrap();
    for file in [
        "main.idx",
        "main.ilg",
        "main.synctex.gz",
        "chapters/signal.aux",
    ] {
        assert!(out.join(file).metadata().unwrap().len() > 0);
    }
    let index = fs::read_to_string(out.join("main.ind")).unwrap();
    assert!(
        index.contains(r"\item amplitude, 2") && index.contains(r"\item sampling, 1, 2"),
        "{index}"
    );
}
