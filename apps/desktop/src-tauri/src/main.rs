#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod build;
mod project;
mod session;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use session::{Failure, OpenedDocument, Session, navigation};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

type Workspace = Arc<Mutex<Session>>;

async fn run_io<T: Send + 'static>(
    state: &Workspace,
    operation: impl FnOnce(&mut Session) -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    let workspace = Arc::clone(state);
    tauri::async_runtime::spawn_blocking(move || {
        let mut session = workspace.try_lock().map_err(|_| {
            Failure::new("busy", "Another file operation is in progress. Try again.")
        })?;
        operation(&mut session)
    })
    .await
    .map_err(|_| Failure::new("worker", "The file operation was interrupted."))?
}

#[tauri::command]
async fn open_document(
    window: WebviewWindow,
    state: State<'_, Workspace>,
    current: Option<u32>,
) -> Result<Option<OpenedDocument>, Failure> {
    let selection = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Open a LaTeX document")
        .add_filter("LaTeX documents", &["tex"])
        .add_filter("LaTeX source files", &["tex", "sty", "cls", "bib", "ltx"])
        .blocking_pick_file();
    let Some(selection) = selection else {
        return Ok(None);
    };
    let path = selection
        .into_path()
        .map_err(|_| Failure::new("path", "Choose a local file."))?;
    run_io(&state, move |session| {
        session.open(current, &path).map(Some)
    })
    .await
}

#[tauri::command]
async fn open_project(
    window: WebviewWindow,
    state: State<'_, Workspace>,
    current: Option<u32>,
) -> Result<Option<project::OpenedProject>, Failure> {
    let selection = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Open a LaTeX project")
        .blocking_pick_folder();
    let Some(selection) = selection else {
        return Ok(None);
    };
    let folder = selection
        .into_path()
        .map_err(|_| Failure::new("path", "Choose a local folder."))?;
    run_io(&state, move |session| {
        session.open_project(current, &folder).map(Some)
    })
    .await
}

#[tauri::command]
async fn open_project_file(
    state: State<'_, Workspace>,
    project_id: u32,
    entry: u32,
) -> Result<OpenedDocument, Failure> {
    run_io(&state, move |session| session.open_entry(project_id, entry)).await
}

#[tauri::command]
async fn set_main_document(
    state: State<'_, Workspace>,
    project_id: u32,
    id: u32,
) -> Result<u32, Failure> {
    run_io(&state, move |session| session.set_main(project_id, id)).await
}

#[tauri::command]
async fn close_project(state: State<'_, Workspace>, project_id: u32) -> Result<(), Failure> {
    run_io(&state, move |session| session.close_project(project_id)).await
}

fn example_path(directory: &Path) -> std::io::Result<PathBuf> {
    let path = directory.join("Circle Geometry.tex");
    if !path.try_exists()? {
        std::fs::create_dir_all(directory)?;
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.write_all(include_bytes!("../examples/circle.tex"))?;
        file.persist_noclobber(&path)?;
    }
    Ok(path)
}

#[tauri::command]
async fn open_example(
    window: WebviewWindow,
    state: State<'_, Workspace>,
) -> Result<OpenedDocument, Failure> {
    let directory = window
        .path()
        .app_local_data_dir()
        .map_err(|_| Failure::new("path", "Could not find the app data directory."))?;
    run_io(&state, move |session| {
        let path = example_path(&directory)
            .map_err(|e| Failure::new("file", format!("Could not prepare the example. {e}")))?;
        session.open(None, &path)
    })
    .await
}

#[tauri::command]
async fn save_document(
    state: State<'_, Workspace>,
    id: u32,
    revision: u64,
    text: String,
) -> Result<u64, Failure> {
    run_io(&state, move |session| session.save(id, revision, &text)).await
}

#[tauri::command]
async fn reload_document(state: State<'_, Workspace>, id: u32) -> Result<OpenedDocument, Failure> {
    run_io(&state, move |session| session.reload(id)).await
}

#[tauri::command]
async fn close_document(state: State<'_, Workspace>, id: u32) -> Result<(), Failure> {
    run_io(&state, move |session| session.close(id)).await
}

#[tauri::command]
async fn start_build(
    state: State<'_, Workspace>,
    workspace: u32,
    main: Option<u32>,
    engine: build::BuildEngine,
    revisions: Vec<(u32, u64)>,
    trust: bool,
    progress: tauri::ipc::Channel<build::Progress>,
) -> Result<build::Report, Failure> {
    let job = run_io(&state, move |session| {
        session.start_build(workspace, main, engine.into(), &revisions, trust)
    })
    .await?;
    let shared = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        // The editor can still read and save documents while the tools run.
        let attempt = job.run(|event| {
            let _ = progress.send(event);
        });
        let mut session = shared.lock().map_err(|_| Failure::stale())?;
        session.finish_build(&job, attempt)
    })
    .await
    .map_err(|_| Failure::new("worker", "The build worker was interrupted."))?
}

#[tauri::command]
async fn cancel_build(state: State<'_, Workspace>, build_id: u32) -> Result<(), Failure> {
    state
        .lock()
        .map_err(|_| Failure::stale())?
        .builds
        .cancel(build_id)
}

#[tauri::command]
async fn navigate(
    state: State<'_, Workspace>,
    workspace: u32,
    request: navigation::Request,
) -> Result<navigation::Destination, Failure> {
    let task = run_io(&state, move |session| session.navigate(workspace, request)).await?;
    let shared = Arc::clone(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let hit = task.run()?;
        shared
            .lock()
            .map_err(|_| Failure::stale())?
            .destination(&task, hit)
    })
    .await
    .map_err(|_| Failure::new("worker", "Navigation was interrupted."))?
}

#[tauri::command]
async fn read_preview(
    state: State<'_, Workspace>,
    pdf_id: u32,
) -> Result<tauri::ipc::Response, Failure> {
    let output = run_io(&state, move |session| session.builds.output(pdf_id)).await?;
    tauri::async_runtime::spawn_blocking(move || output.preview().map(tauri::ipc::Response::new))
        .await
        .map_err(|_| Failure::new("worker", "The preview was interrupted."))?
}

#[tauri::command]
async fn export_pdf(
    window: WebviewWindow,
    state: State<'_, Workspace>,
    pdf_id: u32,
) -> Result<bool, Failure> {
    let output = run_io(&state, move |session| session.builds.output(pdf_id)).await?;
    let name = output.pdf.file_name().unwrap_or_default().to_string_lossy();
    let selection = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Export PDF to a new file")
        .set_file_name(name.as_ref())
        .add_filter("PDF documents", &["pdf"])
        .blocking_save_file();
    let Some(selection) = selection else {
        return Ok(false);
    };
    let destination = selection
        .into_path()
        .map_err(|_| Failure::new("path", "Choose a local file."))?;
    run_io(&state, move |session| {
        session.builds.output(pdf_id)?.export(&destination)?;
        Ok(true)
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(Workspace::default())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed)
                && let Ok(mut session) = window.state::<Workspace>().lock()
            {
                session.cancel_navigation();
                session.builds.shutdown();
            }
        })
        .invoke_handler(tauri::generate_handler![
            start_build,
            cancel_build,
            navigate,
            read_preview,
            export_pdf,
            open_document,
            open_project,
            open_project_file,
            set_main_document,
            close_project,
            open_example,
            save_document,
            reload_document,
            close_document
        ])
        .run(tauri::generate_context!())
        .expect("TeXCraft Studio could not start.");
}

#[test]
fn example_is_created_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = example_path(dir.path()).unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("\\documentclass")
    );
    std::fs::write(&path, "My changes").unwrap();
    let reopened = example_path(dir.path()).unwrap();
    assert_eq!(std::fs::read_to_string(reopened).unwrap(), "My changes");
}
