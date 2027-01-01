use super::*;
use std::fs;

fn request(id: u32) -> Request {
    Request::Labels {
        document_id: id,
        action: LabelAction::Complete,
        line: 1,
        character: 0,
        buffers: vec![(id, String::new())],
        trust: true,
    }
}

#[test]
fn rejects_stale_requests_and_unindexed_targets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.tex");
    fs::write(&path, "Test").unwrap();
    let mut session = Session::default();
    let id = session.open(None, &path).unwrap().id;
    let mut denied = request(id);
    if let Request::Labels { trust, .. } = &mut denied {
        *trust = false;
    }
    assert!(session.navigate(id, denied).is_err());
    assert!(session.navigate(id + 1, request(id)).is_err());
    let old = session.navigate(id, request(id)).unwrap();
    let task = session.navigate(id, request(id)).unwrap();
    assert!(old.run().is_err());
    let hit = |path| Match::Source {
        path,
        line: 1,
        character: 0,
    };
    assert!(
        session
            .destination(&task, hit(dir.path().join("unknown.tex")))
            .is_err()
    );
    session.close(id).unwrap();
    assert!(session.destination(&task, hit(path)).is_err());
}

#[test]
fn bridge_requires_typed_ids_and_valid_page_positions() {
    let request =
        serde_json::from_str::<Request>(r#"{"kind":"forward","pdfId":3,"documentId":4,"line":2}"#)
            .unwrap();
    assert!(matches!(
        request,
        Request::Forward {
            pdf_id: 3,
            document_id: 4,
            line: 2
        }
    ));
    assert!(
        serde_json::from_str::<Request>(r#"{"kind":"forward","pdfId":3,"path":"a.tex","line":2}"#)
            .is_err()
    );
    let reply = Destination::Source {
        target: Target::Project { entry: 0 },
        line: 2,
        character: 0,
    };
    assert_eq!(
        serde_json::to_value(reply).unwrap(),
        serde_json::json!({"kind":"source","target":{"kind":"project","entry":0},"line":2,"character":0})
    );
}

#[test]
#[ignore = "requires MiKTeX, latexmk, Perl, and SyncTeX"]
fn synctex_round_trip_on_page_two_and_missing_map() {
    let dir = tempfile::Builder::new()
        .prefix("SyncTeX project ")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../crates/texcraft-core/tests/fixtures/references");
    fs::create_dir(root.join("parts")).unwrap();
    let text = fs::read_to_string(source.join("main.tex"))
        .unwrap()
        .replace("\\input", "\\newpage\n\\input");
    fs::write(root.join("main.tex"), text.replace("\r\n", "\n")).unwrap();
    fs::copy(source.join("parts/data.tex"), root.join("parts/data.tex")).unwrap();
    let mut s = Session::default();
    let workspace = s.open_project(None, root).unwrap().id;
    let main = s.open_entry(workspace, 0).unwrap();
    let chapter = s.open_entry(workspace, 1).unwrap();
    s.set_main(workspace, main.id).unwrap();
    let job = s
        .start_build(
            workspace,
            Some(0),
            texcraft_core::Engine::PdfLaTeX,
            &[(main.id, 0), (chapter.id, 0)],
            true,
        )
        .unwrap();
    let report = s.finish_build(&job, job.run(|_| {})).unwrap();
    let pdf_id = job.id;
    let out = s
        .builds
        .output(pdf_id)
        .unwrap_or_else(|_| panic!("{report:?}"));
    let forward = |pdf_id| Request::Forward {
        pdf_id,
        document_id: chapter.id,
        line: 2,
    };
    assert!(s.navigate(workspace, forward(pdf_id + 1)).is_err());
    let task = s.navigate(workspace, forward(pdf_id)).unwrap();
    let Destination::Page { page, x, y } = s.destination(&task, task.run().unwrap()).unwrap()
    else {
        panic!("Expected a PDF point")
    };
    assert_eq!(page, 2);
    s.close(chapter.id).unwrap();
    let task = s
        .navigate(workspace, Request::Reverse { pdf_id, page, x, y })
        .unwrap();
    let hit = s.destination(&task, task.run().unwrap()).unwrap();
    assert!(
        matches!(
            hit,
            Destination::Source {
                target: Target::Project { entry: 1 },
                line: 2,
                ..
            }
        ),
        "{hit:?}"
    );
    fs::remove_file(out.pdf.with_extension("synctex.gz")).unwrap();
    assert!(task.run().is_err());
    assert!(out.preview().unwrap().starts_with(b"%PDF-"));
}

#[test]
#[ignore = "requires TexLab on PATH"]
fn texlab_completes_and_resolves_unsaved_labels_across_files() {
    let dir = tempfile::Builder::new()
        .prefix("Label α ")
        .tempdir()
        .unwrap();
    let root = dir.path();
    fs::write(root.join("main.tex"), "Draft").unwrap();
    fs::write(root.join("chapter.tex"), "Chapter").unwrap();
    let mut s = Session::default();
    let workspace = s.open_project(None, root).unwrap().id;
    let main = s.open_entry(workspace, 1).unwrap();
    let chapter = s.open_entry(workspace, 0).unwrap();
    let text = concat!(
        "\\documentclass{article}\n\\begin{document}\n",
        "📝 See \\ref{sec:area}\n\\input{chapter}\n\\end{document}"
    );
    let query = |action| Request::Labels {
        document_id: main.id,
        action,
        line: 3,
        character: 12,
        trust: true,
        buffers: vec![
            (chapter.id, "\\section{α}\\label{sec:area}".into()),
            (main.id, text.into()),
        ],
    };
    let task = s.navigate(workspace, query(LabelAction::Complete)).unwrap();
    let result = task.run().unwrap();
    assert!(
        matches!(&result, Match::Labels(labels) if labels.iter().any(|label| label == "sec:area")),
        "{result:?}"
    );
    let task = s
        .navigate(workspace, query(LabelAction::Definition))
        .unwrap();
    let result = s.destination(&task, task.run().unwrap()).unwrap();
    assert!(
        matches!(
            result,
            Destination::Source {
                target: Target::Project { entry: 0 },
                line: 1,
                character: 18
            }
        ),
        "{result:?}"
    );
    assert_eq!(
        fs::read_to_string(root.join("chapter.tex")).unwrap(),
        "Chapter"
    );
}
