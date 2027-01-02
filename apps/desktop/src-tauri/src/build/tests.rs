use super::*;
use crate::session::Session;

#[test]
fn incomplete_dependency_metadata_is_never_used_for_cache_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.fdb_latexmk");
    fs::write(&path, "1234").unwrap();
    assert_eq!(read_bounded_utf8(&path, 4).as_deref(), Some("1234"));
    assert!(read_bounded_utf8(&path, 3).is_none());
    fs::write(&path, [0xff]).unwrap();
    assert!(read_bounded_utf8(&path, 4).is_none());
}

#[test]
fn trust_main_and_revision_checks_precede_process_execution() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.tex");
    fs::write(&path, "Draft").unwrap();
    let mut builds = Builds::default();
    let root = dir.path().to_owned();
    assert!(
        builds
            .begin(1, root.clone(), path.clone(), Engine::PdfLaTeX, false)
            .is_err()
    );
    for name in ["-rc.tex", "file.bib", "bad&name.tex"] {
        assert!(
            builds
                .begin(1, root.clone(), root.join(name), Engine::PdfLaTeX, true)
                .is_err()
        );
    }
    let job = builds
        .begin(1, root.clone(), path.clone(), Engine::PdfLaTeX, true)
        .unwrap();
    assert!(
        builds
            .begin(2, root, path.clone(), Engine::PdfLaTeX, true)
            .is_err()
    );
    assert!(builds.cancel(2).is_err());
    assert!(!job.canceled.load(Ordering::Acquire));
    builds.cancel(1).unwrap();
    assert!(job.canceled.load(Ordering::Acquire));
    let report = builds
        .finish(
            &job,
            Attempt {
                directory: None,
                cache: None,
                distribution: None,
                incremental: false,
                passes: 0,
                duration_ms: 0,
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
    assert_eq!(report.engine, BuildEngine::PdfLaTeX);
    assert_eq!(report.warnings.rejected_index_entries, 0);
    assert_eq!(report.warnings.unresolved_citation, None);

    let mut session = Session::default();
    let project = session.open_project(None, dir.path()).unwrap();
    assert!(
        session
            .start_build(project.id, None, Engine::PdfLaTeX, &[], true)
            .is_err()
    );
    session.close_project(project.id).unwrap();
    let id = session.open(None, &path).unwrap().id;
    assert!(
        session
            .start_build(id, None, Engine::PdfLaTeX, &[(id, 1)], true)
            .is_err()
    );
    assert!(
        session
            .start_build(id, None, Engine::PdfLaTeX, &[(id, 0)], false)
            .is_err()
    );
    session.builds.idle().unwrap();
    fs::write(&path, "External edit").unwrap();
    assert!(
        session
            .start_build(id, None, Engine::PdfLaTeX, &[(id, 0)], true)
            .is_err()
    );
    assert_eq!(fs::read(path).unwrap(), b"External edit");
}

#[test]
fn build_engine_serde_and_default_match_bridge_contract() {
    assert_eq!(BuildEngine::default(), BuildEngine::PdfLaTeX);
    for (wire, expected, core) in [
        ("\"pdflatex\"", BuildEngine::PdfLaTeX, Engine::PdfLaTeX),
        ("\"xelatex\"", BuildEngine::XeLaTeX, Engine::XeLaTeX),
        ("\"lualatex\"", BuildEngine::LuaLaTeX, Engine::LuaLaTeX),
    ] {
        let parsed: BuildEngine = serde_json::from_str(wire).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(serde_json::to_string(&parsed).unwrap(), wire);
        assert_eq!(Engine::from(parsed), core);
        assert_eq!(BuildEngine::from(core), parsed);
    }
    for invalid in ["\"latex\"", "\"pdftex\"", "\"xelatex --shell-escape\""] {
        assert!(serde_json::from_str::<BuildEngine>(invalid).is_err());
    }
}

#[test]
fn tool_detection_excludes_the_project_and_reports_missing_programs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for engine in [Engine::PdfLaTeX, Engine::XeLaTeX, Engine::LuaLaTeX] {
        fs::write(
            root.join(format!(
                "{}{}",
                engine.program(),
                std::env::consts::EXE_SUFFIX
            )),
            "",
        )
        .unwrap();
        assert!(
            matches!(
                process::discover_tools(root.as_os_str(), &root, engine),
                Err(BuildError::Setup(msg)) if msg.contains(engine.label())
            ),
            "project-local {} must be ignored",
            engine.program()
        );
    }

    // These placeholders exercise discovery only. No process may start until all tools resolve.
    for engine in [Engine::PdfLaTeX, Engine::XeLaTeX, Engine::LuaLaTeX] {
        let tools = tempfile::tempdir().unwrap();
        fs::write(
            tools.path().join(format!(
                "{}{}",
                engine.program(),
                std::env::consts::EXE_SUFFIX
            )),
            "",
        )
        .unwrap();
        assert!(matches!(
            process::discover_tools(tools.path().as_os_str(), &root, engine),
            Err(BuildError::Setup(msg)) if msg.contains("kpsewhich")
        ));
        fs::write(
            tools
                .path()
                .join(format!("kpsewhich{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
        assert!(matches!(
            process::discover_tools(tools.path().as_os_str(), &root, engine),
            Err(BuildError::Setup(msg)) if msg.contains("latexmk")
        ));
        fs::write(
            tools
                .path()
                .join(format!("latexmk{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
        let found = process::discover_tools(tools.path().as_os_str(), &root, engine).unwrap();
        assert_eq!(found.perl, None);
    }

    // Prefer companion tools from the selected engine's own directory on mixed PATHs.
    let miktex = tempfile::tempdir().unwrap();
    let texlive = tempfile::tempdir().unwrap();
    for name in ["pdflatex", "kpsewhich", "latexmk"] {
        fs::write(
            miktex
                .path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
    }
    for name in ["xelatex", "kpsewhich", "latexmk"] {
        fs::write(
            texlive
                .path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX)),
            "",
        )
        .unwrap();
    }
    let mixed = std::env::join_paths([miktex.path(), texlive.path()]).unwrap();
    let found = process::discover_tools(&mixed, &root, Engine::XeLaTeX).unwrap();
    assert_eq!(found.engine.parent(), Some(texlive.path()));
    assert_eq!(found.kpsewhich.parent(), Some(texlive.path()));
    assert_eq!(found.latexmk.parent(), Some(texlive.path()));
    let first_dir = std::env::split_paths(&found.search).next().unwrap();
    assert_eq!(first_dir, texlive.path());
}

#[test]
fn profile_validation_supports_miktex_and_texlive_across_all_engines() {
    let dir = tempfile::tempdir().unwrap();
    let tools_with_perl = process::DiscoveredTools {
        engine: dir.path().join("engine"),
        kpsewhich: dir.path().join("kpsewhich"),
        latexmk: dir.path().join("latexmk"),
        perl: Some(dir.path().join("perl")),
        search: dir.path().as_os_str().into(),
    };
    let tools_without_perl = process::DiscoveredTools {
        engine: dir.path().join("engine"),
        kpsewhich: dir.path().join("kpsewhich"),
        latexmk: dir.path().join("latexmk"),
        perl: None,
        search: dir.path().as_os_str().into(),
    };

    for (distribution, banner, tools) in [
        (
            Distribution::MiKTeX,
            "MiKTeX-pdfTeX 4.27 (MiKTeX 26.5)",
            &tools_with_perl,
        ),
        (
            Distribution::TeXLive,
            "XeTeX 3.141592653-2.6-0.999996 (TeX Live 2025)",
            &tools_without_perl,
        ),
    ] {
        for engine in [Engine::PdfLaTeX, Engine::XeLaTeX, Engine::LuaLaTeX] {
            let mut probed = Vec::new();
            let checked = process::verify_profile(tools, engine, |_, args, name, _| {
                probed.push((
                    name.to_owned(),
                    args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
                ));
                Ok(match name {
                    "engine.txt" => banner.to_owned(),
                    "format.txt" => format!("/texmf/web2c/{}", engine.format_file()),
                    _ => "ok".to_owned(),
                })
            })
            .unwrap();
            assert_eq!(checked.distribution, distribution);
            let format_arg = format!("--engine={}", engine.format_engine());
            assert!(probed.iter().any(|(name, args)| {
                name == "format.txt" && args == &[format_arg.as_str(), engine.format_file()]
            }));
            assert_eq!(
                probed.iter().any(|(name, _)| name == "perl.txt"),
                distribution == Distribution::MiKTeX
            );

            // Missing format produces a distribution- and engine-specific kpsewhich hint.
            let missing_fmt = process::verify_profile(tools, engine, |_, _, name, _| {
                Ok(match name {
                    "engine.txt" => banner.to_owned(),
                    "format.txt" => String::new(),
                    _ => "ok".to_owned(),
                })
            });
            assert!(matches!(
                missing_fmt,
                Err(BuildError::Setup(msg))
                    if msg.contains(engine.format_file())
                        && msg.contains(engine.format_engine())
                        && msg.contains(distribution.label())
            ));
        }
    }

    // MiKTeX fails before format/latexmk probes when Perl is missing.
    let miktex_no_perl =
        process::verify_profile(&tools_without_perl, Engine::PdfLaTeX, |_, _, name, _| {
            assert_eq!(name, "engine.txt");
            Ok("MiKTeX-pdfTeX 4.27 (MiKTeX 26.5)".into())
        });
    assert!(matches!(miktex_no_perl, Err(BuildError::Setup(msg)) if msg.contains("Perl")));

    // TeX Live without external Perl reports latexmk and Perl if latexmk -norc -v fails.
    let texlive_bad_latexmk = process::verify_profile(
        &tools_without_perl,
        Engine::XeLaTeX,
        |_, _, name, hint| match name {
            "engine.txt" => Ok("XeTeX (TeX Live 2025)".into()),
            "format.txt" => Ok("/usr/local/texlive/xelatex.fmt".into()),
            "latexmk.txt" => Err(BuildError::Setup(hint())),
            _ => unreachable!("{name}"),
        },
    );
    assert!(matches!(
        texlive_bad_latexmk,
        Err(BuildError::Setup(msg)) if msg.contains("TeX Live") && msg.contains("Perl")
    ));

    // Unrecognized distribution is rejected clearly.
    let unknown = process::verify_profile(&tools_with_perl, Engine::LuaLaTeX, |_, _, _, _| {
        Ok("CustomTeX 1.0".into())
    });
    assert!(matches!(
        unknown,
        Err(BuildError::Setup(msg)) if msg.contains("LuaLaTeX") && msg.contains("TeX Live")
    ));
}

#[test]
fn build_command_applies_distribution_options_and_env() {
    let out = Path::new("/tmp/out");
    for distribution in [Distribution::MiKTeX, Distribution::TeXLive] {
        for engine in [Engine::PdfLaTeX, Engine::XeLaTeX, Engine::LuaLaTeX] {
            let cmd = build_command(
                Path::new("latexmk"),
                distribution,
                engine,
                out,
                OsStr::new("main.tex"),
            );
            let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
            for expected in latexmk_options(distribution, engine) {
                assert!(args.iter().any(|arg| arg == expected), "{args:?}");
            }
            assert_eq!(args.last().map(|s| s.as_ref()), Some("main.tex"));
            let envs: Vec<_> = cmd
                .get_envs()
                .map(|(k, v)| (k.to_str().unwrap(), v.and_then(|s| s.to_str())))
                .collect();
            match distribution {
                Distribution::MiKTeX => assert!(envs.is_empty(), "{envs:?}"),
                Distribution::TeXLive => {
                    assert_eq!(envs, vec![("max_print_line", Some("4096"))]);
                }
            }
        }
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
                Engine::PdfLaTeX,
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
                    cache: None,
                    distribution: Some(Distribution::TeXLive),
                    incremental: id == 2,
                    passes: if id == 1 { 2 } else { 1 },
                    duration_ms: 120,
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
        assert_eq!(json["engine"], "pdflatex");
        assert_eq!(json["distribution"], "TeX Live");
        assert_eq!(json["incremental"], id == 2);
        assert_eq!(json["passes"], if id == 1 { 2 } else { 1 });
        assert_eq!(json["durationMs"], 120);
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
fn incremental_cache_tracks_dependencies_invalidates_changes_and_isolates_failures() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path().canonicalize().unwrap();
    let main = root.join("main.tex");
    let chapter = root.join("parts/data.tex");
    let style = root.join("custom.sty");
    fs::create_dir(root.join("parts")).unwrap();
    fs::write(&main, "\\input{parts/data}\n").unwrap();
    fs::write(&chapter, "Value AAA1\n").unwrap();
    fs::write(&style, "\\newcommand{\\Tag}{T1}\n").unwrap();

    let mut cache = BuildCache::new(
        root.clone(),
        main.clone(),
        Engine::PdfLaTeX,
        Distribution::MiKTeX,
    )
    .unwrap();
    let fdb_path = cache.directory.path().join("main.fdb_latexmk");
    let fdb = concat!(
        "# Fdb version 4\n",
        "[\"pdflatex\"] 1.0 \"main.tex\" \"/tmp/main.pdf\" \"main\" 1.1 0\n",
        "  \"main.tex\" 1700 19 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \"\"\n",
        "  \"parts/data.tex\" 1700 11 bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb \"\"\n",
        "  \"custom.sty\" 1700 23 cccccccccccccccccccccccccccccccc \"\"\n",
        "  \"../outside.tex\" 1700 10 dddddddddddddddddddddddddddddddd \"\"\n",
    );
    fs::write(&fdb_path, fdb).unwrap();
    cache.refresh_dependencies(fdb);
    assert_eq!(cache.dependencies.len(), 3);
    assert!(!cache.dependencies.contains_key("../outside.tex"));

    // Unchanged sources leave .fdb_latexmk untouched.
    cache.prepare_incremental(&fdb_path).unwrap();
    assert_eq!(fs::read_to_string(&fdb_path).unwrap(), fdb);

    // Same-length, same-mtime edit invalidates only the edited dependency.
    let mtime = fs::metadata(&chapter).unwrap().modified().unwrap();
    fs::write(&chapter, "Value BBB2\n").unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&chapter)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    cache.prepare_incremental(&fdb_path).unwrap();
    let updated = fs::read_to_string(&fdb_path).unwrap();
    assert!(
        updated.contains("  \"parts/data.tex\" 0 0 00000000000000000000000000000000 \"\"\n"),
        "{updated}"
    );
    assert!(
        updated.contains("  \"main.tex\" 1700 19 aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa \"\"\n"),
        "{updated}"
    );

    // Deleting a tracked dependency also invalidates its record.
    fs::remove_file(&style).unwrap();
    cache.prepare_incremental(&fdb_path).unwrap();
    let updated = fs::read_to_string(&fdb_path).unwrap();
    assert!(
        updated.contains("  \"custom.sty\" 0 0 00000000000000000000000000000000 \"\"\n"),
        "{updated}"
    );

    // Publishing creates independent PDF and SyncTeX copies isolated from cache overwrites.
    let cache_pdf = cache.directory.path().join("main.pdf");
    let cache_map = cache.directory.path().join("main.synctex.gz");
    fs::write(&cache_pdf, b"%PDF-1.7 original").unwrap();
    fs::write(&cache_map, b"synctex-v1").unwrap();
    let (pub_dir, pub_pdf) = publish_output(&cache_pdf).unwrap();
    fs::write(&cache_pdf, b"corrupted").unwrap();
    fs::remove_file(&cache_map).unwrap();
    assert_eq!(fs::read(&pub_pdf).unwrap(), b"%PDF-1.7 original");
    assert_eq!(
        fs::read(pub_pdf.with_extension("synctex.gz")).unwrap(),
        b"synctex-v1"
    );

    // Verify Builds cache lifecycle across setup failure, engine switch, and compile failure.
    let mut builds = Builds::default();
    let job1 = builds
        .begin(1, root.clone(), main.clone(), Engine::PdfLaTeX, true)
        .unwrap();
    assert!(job1.cache.lock().unwrap().is_none());
    let report1 = builds
        .finish(
            &job1,
            Attempt {
                directory: Some(pub_dir),
                cache: Some(cache),
                distribution: Some(Distribution::MiKTeX),
                incremental: false,
                passes: 2,
                duration_ms: 500,
                result: Ok(Compiled {
                    pdf: pub_pdf.clone(),
                    warnings: BuildWarnings::default(),
                }),
                log: String::new(),
            },
            None,
        )
        .unwrap();
    assert_eq!(report1.status, "success");
    assert!(builds.cache_dir().is_some());

    // Pre-compile setup failure preserves the untouched cache and previous PDF + map.
    let job2 = builds
        .begin(2, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let preserved_cache = job2.cache.lock().unwrap().take();
    assert!(preserved_cache.is_some());
    let report2 = builds
        .finish(
            &job2,
            Attempt {
                directory: None,
                cache: preserved_cache,
                distribution: None,
                incremental: false,
                passes: 0,
                duration_ms: 10,
                result: Err(BuildError::Setup("Missing Perl".into())),
                log: String::new(),
            },
            None,
        )
        .unwrap();
    assert_eq!(report2.status, "setup");
    assert_eq!(report2.pdf_id, Some(1));
    assert!(builds.cache_dir().is_some());

    // Switching engines discards the old engine's cache while preserving trust and last_pdf.
    let job3 = builds
        .begin(3, root.clone(), main.clone(), Engine::XeLaTeX, false)
        .unwrap();
    assert!(job3.cache.lock().unwrap().is_none());
    let report3 = builds
        .finish(
            &job3,
            Attempt {
                directory: None,
                cache: None,
                distribution: Some(Distribution::MiKTeX),
                incremental: false,
                passes: 1,
                duration_ms: 90,
                result: Err(BuildError::Failed("Compilation failed".into())),
                log: String::new(),
            },
            None,
        )
        .unwrap();
    assert_eq!(report3.status, "failed");
    assert_eq!(report3.pdf_id, Some(1));
    assert!(builds.cache_dir().is_none());
    let preserved = builds.output(1).unwrap();
    assert_eq!(preserved.preview().unwrap(), b"%PDF-1.7 original");
    assert_eq!(
        fs::read(preserved.pdf.with_extension("synctex.gz")).unwrap(),
        b"synctex-v1"
    );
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
    let job = builds
        .begin(1, root.clone(), main.clone(), Engine::PdfLaTeX, true)
        .unwrap();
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
    let job = builds
        .begin(2, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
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

    let job = builds
        .begin(3, root, main, Engine::PdfLaTeX, false)
        .unwrap();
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
            .begin(id, root.clone(), main.clone(), Engine::PdfLaTeX, id == 1)
            .unwrap();
        let result = builds.finish(&job, job.run(|_| {}), None).unwrap();
        assert_eq!(result.status, "success", "{result:?}");
        assert_eq!(result.pdf_id, Some(id));
        assert_eq!(result.incremental, id == 2);
        assert_eq!(result.warnings.unresolved_citation.as_deref(), expected);
        let out = builds.current_output(id).unwrap();
        assert!(out.preview().unwrap().starts_with(b"%PDF-"));
        assert!(out.pdf.with_extension("synctex.gz").exists());
        let bbl = fs::read_to_string(
            builds
                .cache_dir()
                .unwrap()
                .join(filename)
                .with_extension("bbl"),
        )
        .unwrap();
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
    let compile = |builds: &mut Builds, id, text: &str| {
        fs::write(&chapter, text).unwrap();
        let job = builds
            .begin(id, root.clone(), main.clone(), Engine::PdfLaTeX, id == 1)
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
        &mut builds,
        1,
        &original.replace("index{amplitude}", "index{signal!wave!amplitude!unit}"),
    );
    assert_eq!(rejected.status, "success", "{rejected:?}");
    assert!(!rejected.incremental);
    assert_eq!(rejected.pdf_id, Some(1));
    assert_eq!(
        serde_json::to_value(&rejected).unwrap()["rejectedIndexEntries"],
        1
    );
    assert!(rejected.log.contains("!! Input index error"));
    let repaired = compile(&mut builds, 2, &original);
    assert_eq!(repaired.status, "success", "{repaired:?}");
    assert!(repaired.incremental);
    assert_eq!(
        serde_json::to_value(&repaired).unwrap()["rejectedIndexEntries"],
        0
    );
    let cache = builds.cache_dir().unwrap();
    for file in [
        "main.idx",
        "main.ilg",
        "main.synctex.gz",
        "chapters/signal.aux",
    ] {
        assert!(cache.join(file).metadata().unwrap().len() > 0);
    }
    let index = fs::read_to_string(cache.join("main.ind")).unwrap();
    assert!(
        index.contains(r"\item amplitude, 2") && index.contains(r"\item sampling, 1, 2"),
        "{index}"
    );
    let output_before_failure = builds.output(2).unwrap();
    let pdf_before = output_before_failure.preview().unwrap();
    let map_before = fs::read(output_before_failure.pdf.with_extension("synctex.gz")).unwrap();

    let missing = compile(&mut builds, 3, &original.replace("wave.png", "absent.png"));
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
    assert_eq!(output.preview().unwrap(), pdf_before);
    assert_eq!(
        fs::read(output.pdf.with_extension("synctex.gz")).unwrap(),
        map_before
    );
}

#[test]
#[ignore = "requires MiKTeX or TeX Live with pdfLaTeX, XeLaTeX, LuaLaTeX, fontspec, lmodern, latexmk and SyncTeX"]
fn engine_selection_builds_fonts_preserves_pairing_and_reports_missing_dependencies() {
    use crate::session::navigation::Match;

    let dir = tempfile::Builder::new()
        .prefix("Typography résumé ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/fonts");
    let pdflatex_main = root.join("pdflatex.tex");
    let unicode_main = root.join("unicode.tex");
    let specimen = root.join("sections/specimen.tex");
    fs::create_dir(root.join("sections")).unwrap();
    fs::copy(sample.join("pdflatex.tex"), &pdflatex_main).unwrap();
    let unicode_original = fs::read_to_string(sample.join("unicode.tex")).unwrap();
    fs::write(&unicode_main, &unicode_original).unwrap();
    fs::copy(sample.join("sections/specimen.tex"), &specimen).unwrap();

    let (project, _) = Project::scan(10, &root).unwrap();
    let specimen_entry = project.entry_for(&specimen).unwrap();
    let unicode_entry = project.entry_for(&unicode_main).unwrap();
    let mut builds = Builds::default();
    let canceled = AtomicBool::new(false);

    let check_synctex = |output: &Output| {
        let page = output
            .locate(
                &synctex::Query::Source {
                    path: specimen.clone(),
                    line: 2,
                },
                &canceled,
            )
            .unwrap();
        let Match::Page { page, x, y } = page else {
            panic!("Expected SyncTeX page hit");
        };
        assert_eq!(page, 1);
        let source = output
            .locate(
                &synctex::Query::Page(texcraft_core::PdfPoint::new(page, x, y).unwrap()),
                &canceled,
            )
            .unwrap();
        let Match::Source { path, line, .. } = source else {
            panic!("Expected SyncTeX source hit");
        };
        assert_eq!(line, 2);
        assert_eq!(
            Target::resolve(&output.root, &output.main, &path, Some(&project)),
            Some(Target::Project {
                entry: specimen_entry
            })
        );
    };

    // 1. Default pdfLaTeX succeeds on the T1/lmodern document and pairs PDF + SyncTeX.
    let job = builds
        .begin(
            1,
            root.clone(),
            pdflatex_main.clone(),
            Engine::PdfLaTeX,
            true,
        )
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "success", "{report:?}");
    assert_eq!(report.engine, BuildEngine::PdfLaTeX);
    assert!(report.distribution.is_some());
    check_synctex(&builds.current_output(1).unwrap());

    // 2. Compiling fontspec with pdfLaTeX fails cleanly while preserving trust and previous PDF.
    let job = builds
        .begin(
            2,
            root.clone(),
            unicode_main.clone(),
            Engine::PdfLaTeX,
            false,
        )
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "failed", "{report:?}");
    assert_eq!(report.pdf_id, Some(1));
    assert!(report.diagnostics.iter().any(|diag| {
        diag.target.is_none()
            && diag
                .message
                .contains("fontspec package requires either XeTeX or LuaTeX")
    }));
    assert!(builds.current_output(1).is_err());
    assert!(
        builds
            .output(1)
            .unwrap()
            .preview()
            .unwrap()
            .starts_with(b"%PDF-")
    );

    // 3. Switching to XeLaTeX succeeds without re-prompting for trust and refreshes SyncTeX.
    let job = builds
        .begin(
            3,
            root.clone(),
            unicode_main.clone(),
            Engine::XeLaTeX,
            false,
        )
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "success", "{report:?}");
    assert_eq!(report.engine, BuildEngine::XeLaTeX);
    assert_eq!(report.pdf_id, Some(3));
    assert!(builds.output(1).is_err());
    check_synctex(&builds.current_output(3).unwrap());

    // 4. Switching to LuaLaTeX succeeds with a fresh paired PDF + SyncTeX output.
    let job = builds
        .begin(
            4,
            root.clone(),
            unicode_main.clone(),
            Engine::LuaLaTeX,
            false,
        )
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "success", "{report:?}");
    assert_eq!(report.engine, BuildEngine::LuaLaTeX);
    assert_eq!(report.pdf_id, Some(4));
    assert!(builds.output(3).is_err());
    check_synctex(&builds.current_output(4).unwrap());

    // 5. Missing font fails offline with a project diagnostic and preserves the previous PDF.
    fs::write(
        &unicode_main,
        unicode_original.replace("lmroman10-regular.otf", "TeXCraftMissingFont"),
    )
    .unwrap();
    let job = builds
        .begin(
            5,
            root.clone(),
            unicode_main.clone(),
            Engine::LuaLaTeX,
            false,
        )
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "failed", "{report:?}");
    assert_eq!(report.pdf_id, Some(4));
    assert!(report.diagnostics.iter().any(|diag| {
        diag.target
            == Some(Target::Project {
                entry: unicode_entry,
            })
            && diag.message.contains("TeXCraftMissingFont")
    }));
    assert!(builds.current_output(4).is_err());
    assert!(
        builds
            .output(4)
            .unwrap()
            .preview()
            .unwrap()
            .starts_with(b"%PDF-")
    );

    // 6. Missing package fails offline with a project diagnostic and leaves the project clean.
    fs::write(
        &unicode_main,
        unicode_original.replace(
            "\\usepackage{fontspec}",
            "\\usepackage{texcraftmissingpkg}\n\\usepackage{fontspec}",
        ),
    )
    .unwrap();
    let job = builds
        .begin(6, root.clone(), unicode_main, Engine::XeLaTeX, false)
        .unwrap();
    let report = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(report.status, "failed", "{report:?}");
    assert_eq!(report.pdf_id, Some(4));
    assert!(report.diagnostics.iter().any(|diag| {
        diag.target
            == Some(Target::Project {
                entry: unicode_entry,
            })
            && diag.message.contains("texcraftmissingpkg.sty")
    }));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
    assert_eq!(fs::read_dir(root.join("sections")).unwrap().count(), 1);
}

#[test]
#[ignore = "requires MiKTeX or TeX Live with pdfLaTeX, XeLaTeX, graphicx, makeidx, MakeIndex, latexmk, SyncTeX, pdftotext and pdfimages"]
fn incremental_builds_compare_cold_and_warm_invalidate_dependencies_and_preserve_map_on_failure() {
    use crate::session::navigation::Match;

    // Valid minimal 1x1 white PNG to verify image dependency invalidation via pdfimages.
    const ONE_BY_ONE_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08, 0xD7, 0x63, 0xF8,
        0xFF, 0xFF, 0x3F, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0xDC, 0xCC, 0x59, 0xE7, 0x00, 0x00, 0x00,
        0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    let dir = tempfile::Builder::new()
        .prefix("Incremental report ")
        .tempdir()
        .unwrap();
    let root = dir.path().canonicalize().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/illustrated");
    let main = root.join("main.tex");
    let chapter = root.join("chapters/signal.tex");
    let image = root.join("figures/wave.png");
    let style = root.join("custom.sty");
    fs::create_dir(root.join("chapters")).unwrap();
    fs::create_dir(root.join("figures")).unwrap();
    let main_source = fs::read_to_string(sample.join("main.tex"))
        .unwrap()
        .replace(
            "\\usepackage{makeidx}",
            "\\usepackage{makeidx}\n\\usepackage{custom}",
        );
    fs::write(&main, &main_source).unwrap();
    let original_chapter = format!(
        "{}\nNote: \\CustomTag.\n",
        fs::read_to_string(sample.join("chapters/signal.tex"))
            .unwrap()
            .trim_end()
    );
    fs::write(&chapter, &original_chapter).unwrap();
    fs::copy(sample.join("figures/wave.png"), &image).unwrap();
    let original_style = "\\ProvidesPackage{custom}\n\\newcommand{\\CustomTag}{TAG1}\n";
    fs::write(&style, original_style).unwrap();

    let (project, _) = Project::scan(20, &root).unwrap();
    let chapter_entry = project.entry_for(&chapter).unwrap();
    let mut builds = Builds::default();
    let canceled = AtomicBool::new(false);

    let extract_text = |pdf: &Path| {
        let out = Command::new("pdftotext")
            .args([pdf.as_os_str(), OsStr::new("-")])
            .output()
            .expect("pdftotext must be on PATH");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let list_images = |pdf: &Path| {
        let out = Command::new("pdfimages")
            .args([OsStr::new("-list"), pdf.as_os_str()])
            .output()
            .expect("pdfimages must be on PATH");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let verify_synctex = |output: &Output| {
        let page = output
            .locate(
                &synctex::Query::Source {
                    path: chapter.clone(),
                    line: 2,
                },
                &canceled,
            )
            .unwrap();
        let Match::Page { page, x, y } = page else {
            panic!("Expected SyncTeX page hit");
        };
        assert_eq!(page, 2);
        let reverse = output
            .locate(
                &synctex::Query::Page(texcraft_core::PdfPoint::new(page, x, y).unwrap()),
                &canceled,
            )
            .unwrap();
        assert!(matches!(reverse, Match::Source { .. }));
    };

    // 1. Cold build runs multiple passes including MakeIndex.
    let job = builds
        .begin(1, root.clone(), main.clone(), Engine::PdfLaTeX, true)
        .unwrap();
    let cold = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(cold.status, "success", "{cold:?}");
    assert!(!cold.incremental);
    assert!(cold.passes >= 3, "expected cold passes >= 3: {cold:?}");
    let out1 = builds.current_output(1).unwrap();
    let text1 = extract_text(&out1.pdf);
    assert!(
        text1.contains("one second") && text1.contains("TAG1"),
        "{text1}"
    );
    assert!(list_images(&out1.pdf).contains("960   400"));
    verify_synctex(&out1);

    // 2. Warm unchanged build runs zero rules and produces a valid paired PDF and map.
    let job = builds
        .begin(2, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let noop = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(noop.status, "success", "{noop:?}");
    assert!(noop.incremental);
    assert_eq!(noop.passes, 0, "{noop:?}");
    verify_synctex(&builds.current_output(2).unwrap());

    // 3. Same-size, same-mtime chapter edit invalidates only LaTeX (1 pass, no MakeIndex).
    let chapter_mtime = fs::metadata(&chapter).unwrap().modified().unwrap();
    let edited_chapter = original_chapter.replace("one second", "two cycles");
    assert_eq!(edited_chapter.len(), original_chapter.len());
    fs::write(&chapter, &edited_chapter).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&chapter)
        .unwrap()
        .set_modified(chapter_mtime)
        .unwrap();
    let job = builds
        .begin(3, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let warm_edit = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(warm_edit.status, "success", "{warm_edit:?}");
    assert!(warm_edit.incremental);
    assert!(
        warm_edit.passes >= 1 && warm_edit.passes < cold.passes,
        "warm edit ({}) should run fewer passes than cold ({})",
        warm_edit.passes,
        cold.passes
    );
    let out3 = builds.current_output(3).unwrap();
    assert!(extract_text(&out3.pdf).contains("two cycles"));
    verify_synctex(&out3);

    // 4. Local .sty edit with identical byte size and mtime triggers a warm rebuild.
    let style_mtime = fs::metadata(&style).unwrap().modified().unwrap();
    let edited_style = original_style.replace("TAG1", "TAG2");
    assert_eq!(edited_style.len(), original_style.len());
    fs::write(&style, &edited_style).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&style)
        .unwrap()
        .set_modified(style_mtime)
        .unwrap();
    let job = builds
        .begin(4, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let warm_sty = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(warm_sty.status, "success", "{warm_sty:?}");
    assert!(warm_sty.incremental);
    assert!(warm_sty.passes >= 1);
    let out4 = builds.current_output(4).unwrap();
    assert!(extract_text(&out4.pdf).contains("TAG2"));

    // 5. Replacing an included PNG invalidates the image dependency and updates the PDF.
    fs::write(&image, ONE_BY_ONE_PNG).unwrap();
    let job = builds
        .begin(5, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let warm_image = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(warm_image.status, "success", "{warm_image:?}");
    assert!(warm_image.incremental);
    assert!(warm_image.passes >= 1);
    let out5 = builds.current_output(5).unwrap();
    let images5 = list_images(&out5.pdf);
    assert!(
        images5.lines().any(|row| matches!(
            row.split_whitespace().collect::<Vec<_>>().as_slice(),
            [_, _, "image", "1", "1", ..]
        )),
        "{images5}"
    );
    let pdf5_bytes = out5.preview().unwrap();
    let map5_bytes = fs::read(out5.pdf.with_extension("synctex.gz")).unwrap();

    // 6. A failed warm build preserves both the previous PDF and its SyncTeX map byte-for-byte.
    fs::write(&chapter, "\\chapter{Broken}\n\\TeXCraftUndefined\n").unwrap();
    let job = builds
        .begin(6, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let failed = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(failed.status, "failed", "{failed:?}");
    assert!(failed.incremental);
    assert_eq!(failed.pdf_id, Some(5));
    assert_eq!(
        failed.diagnostics[0].target,
        Some(Target::Project {
            entry: chapter_entry
        })
    );
    assert!(builds.cache_dir().is_none());
    let preserved = builds.output(5).unwrap();
    assert_eq!(preserved.preview().unwrap(), pdf5_bytes);
    assert_eq!(
        fs::read(preserved.pdf.with_extension("synctex.gz")).unwrap(),
        map5_bytes
    );
    verify_synctex(&preserved);

    // 7. After repairing the chapter, recovery runs a clean cold build and engine switch resets cache.
    fs::write(&chapter, &original_chapter).unwrap();
    let job = builds
        .begin(7, root.clone(), main.clone(), Engine::PdfLaTeX, false)
        .unwrap();
    let recovered = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(recovered.status, "success", "{recovered:?}");
    assert!(!recovered.incremental);
    let job = builds
        .begin(8, root.clone(), main, Engine::XeLaTeX, false)
        .unwrap();
    let switched = builds
        .finish(&job, job.run(|_| {}), Some(&project))
        .unwrap();
    assert_eq!(switched.status, "success", "{switched:?}");
    assert!(!switched.incremental);
    assert_eq!(switched.engine, BuildEngine::XeLaTeX);

    // Generated files never leak into the source folder.
    assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
    assert_eq!(fs::read_dir(root.join("chapters")).unwrap().count(), 1);
    assert_eq!(fs::read_dir(root.join("figures")).unwrap().count(), 1);
}
