use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::session::Failure;

pub struct Project {
    pub id: u32,
    pub main: Option<u32>,
    pub root: PathBuf,
    files: Vec<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct OpenedProject {
    pub id: u32,
    pub name: String,
    pub files: Vec<Source>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub path: String,
    pub main_eligible: bool,
}

fn access(error: std::io::Error) -> Failure {
    Failure::new(
        "folder",
        format!("Could not read the project folder. {error}"),
    )
}

pub(crate) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

impl Project {
    /// Index names only. A source is read and validated when the user opens it.
    pub fn scan(id: u32, folder: &Path) -> Result<(Self, OpenedProject), Failure> {
        let root = folder.canonicalize().map_err(access)?;
        let mut files = Vec::new();
        let mut folders = vec![root.clone()];
        let mut visited = 0;
        while let Some(dir) = folders.pop() {
            for item in fs::read_dir(dir).map_err(access)? {
                let item = item.map_err(access)?;
                visited += 1;
                if visited > 50_000 {
                    return Err(Failure::new(
                        "size",
                        "This folder contains over 50,000 entries. Choose a smaller project folder.",
                    ));
                }
                let path = item.path();
                let metadata = fs::symlink_metadata(&path).map_err(access)?;
                if is_link(&metadata) {
                    continue;
                }
                if metadata.is_dir() {
                    if !item.file_name().to_string_lossy().starts_with('.') {
                        folders.push(path);
                    }
                } else if metadata.is_file()
                    && matches!(
                        extension(&path).as_str(),
                        "tex" | "ltx" | "bib" | "cls" | "sty"
                    )
                {
                    files.push(path);
                }
            }
        }
        if files.is_empty() {
            return Err(Failure::new(
                "empty",
                "No LaTeX source files were found. Choose a folder with .tex, .ltx, .bib, .cls, or .sty files.",
            ));
        }
        files.sort();
        let sources = files
            .iter()
            .map(|path| Source {
                path: path
                    .strip_prefix(&root)
                    .expect("Paths come from read_dir under the project root")
                    .iter()
                    .map(|part| part.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
                main_eligible: matches!(extension(path).as_str(), "tex" | "ltx"),
            })
            .collect();
        let opened = OpenedProject {
            id,
            name: folder
                .file_name()
                .unwrap_or(folder.as_os_str())
                .to_string_lossy()
                .into_owned(),
            files: sources,
        };
        Ok((
            Self {
                id,
                main: None,
                root,
                files,
            },
            opened,
        ))
    }

    pub fn entry_for(&self, path: &Path) -> Option<u32> {
        self.files
            .binary_search_by(|file| file.as_path().cmp(path))
            .ok()?
            .try_into()
            .ok()
    }

    /// The bridge accepts only indices into this project's immutable catalog.
    /// Reject replaced directories even when a link points back into the project.
    pub fn path(&self, entry: u32) -> Result<&Path, Failure> {
        let path = self.files.get(entry as usize).ok_or_else(Failure::stale)?;
        let parent = path.parent().ok_or_else(Failure::stale)?;
        for component in parent.ancestors() {
            if is_link(&fs::symlink_metadata(component).map_err(access)?) {
                return Err(Failure::new(
                    "link",
                    "Reopen the project without linked files or folders.",
                ));
            }
            if component == self.root {
                break;
            }
        }
        if parent.canonicalize().map_err(access)? != parent {
            return Err(Failure::new(
                "path",
                "The project folder changed. Reopen the project.",
            ));
        }
        Ok(path)
    }

    pub fn set_main(&mut self, entry: u32) -> Result<u32, Failure> {
        let path = self.path(entry)?;
        let metadata = fs::symlink_metadata(path).map_err(access)?;
        if !metadata.is_file()
            || is_link(&metadata)
            || !matches!(extension(path).as_str(), "tex" | "ltx")
        {
            return Err(Failure::new(
                "main",
                "Choose a .tex or .ltx file as the main document.",
            ));
        }
        self.main = Some(entry);
        Ok(entry)
    }
}
