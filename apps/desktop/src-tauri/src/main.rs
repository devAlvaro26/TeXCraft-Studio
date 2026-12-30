#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod project;
mod session;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use session::{Failure, OpenedDocument, Session};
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

fn main() {
    tauri::Builder::default()
        .manage(Workspace::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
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
        .expect("TexCraft Studio could not start.");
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
