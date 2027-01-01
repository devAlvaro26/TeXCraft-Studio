pub mod navigation;

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use texcraft_core::{Engine, LineEnding};
use texcraft_io::{DocumentFile, FileError};

use crate::build::{Attempt, Builds, Job, Report};
use crate::project::{OpenedProject, Project};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedDocument {
    pub id: u32,
    entry: Option<u32>,
    name: String,
    path: String,
    text: String,
    line_ending: &'static str,
    has_bom: bool,
    revision: u64,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    code: &'static str,
    message: String,
    #[serde(rename = "documentId", skip_serializing_if = "Option::is_none")]
    document_id: Option<u32>,
}

impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            document_id: None,
        }
    }

    pub fn stale() -> Self {
        Self::new(
            "stale",
            "The project or document changed. Reopen it and try again.",
        )
    }
}

impl From<FileError> for Failure {
    fn from(error: FileError) -> Self {
        let code = match error {
            FileError::Conflict => "conflict",
            FileError::ReadOnly => "readOnly",
            FileError::Format(_) => "format",
            _ => "file",
        };
        Self::new(code, error.to_string())
    }
}

struct OpenFile {
    entry: Option<u32>,
    file: DocumentFile,
}

#[derive(Default)]
pub struct Session {
    pub builds: Builds,
    navigation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    next_id: u32,
    project: Option<Project>,
    documents: BTreeMap<u32, OpenFile>,
}

impl Session {
    fn allocate(&mut self) -> Result<u32, Failure> {
        self.next_id = self.next_id.checked_add(1).ok_or_else(Failure::stale)?;
        Ok(self.next_id)
    }

    fn check(&self, current: Option<u32>) -> Result<(), Failure> {
        let workspace = self
            .project
            .as_ref()
            .map(|project| project.id)
            .or_else(|| self.documents.keys().next().copied());
        if workspace != current {
            return Err(Failure::stale());
        }
        Ok(())
    }

    pub fn open_project(
        &mut self,
        current: Option<u32>,
        folder: &Path,
    ) -> Result<OpenedProject, Failure> {
        self.check(current)?;
        self.builds.idle()?;
        let (project, opened) = Project::scan(self.allocate()?, folder)?;
        self.cancel_navigation();
        self.builds.reset(false);
        self.project = Some(project);
        self.documents.clear();
        Ok(opened)
    }

    fn project(&self, project_id: u32) -> Result<&Project, Failure> {
        self.project
            .as_ref()
            .filter(|project| project.id == project_id)
            .ok_or_else(Failure::stale)
    }

    pub fn open_entry(&mut self, project_id: u32, entry: u32) -> Result<OpenedDocument, Failure> {
        let path = self.project(project_id)?.path(entry)?.to_owned();
        if self
            .documents
            .values()
            .any(|open| open.entry == Some(entry))
        {
            return Err(Failure::new("duplicate", "This document is already open."));
        }
        self.read(&path, Some(entry))
    }

    pub fn set_main(&mut self, project_id: u32, id: u32) -> Result<u32, Failure> {
        self.builds.idle()?;
        let entry = self
            .documents
            .get(&id)
            .and_then(|open| open.entry)
            .ok_or_else(Failure::stale)?;
        let project = self
            .project
            .as_mut()
            .filter(|p| p.id == project_id)
            .ok_or_else(Failure::stale)?;
        let changed = project.main != Some(entry);
        let selected = project.set_main(entry)?;
        if changed {
            self.cancel_navigation();
            self.builds.reset(true);
        }
        Ok(selected)
    }

    pub fn close_project(&mut self, project_id: u32) -> Result<(), Failure> {
        self.project(project_id)?;
        self.builds.idle()?;
        self.cancel_navigation();
        self.builds.reset(false);
        self.documents.clear();
        self.project = None;
        Ok(())
    }

    pub fn open(&mut self, current: Option<u32>, path: &Path) -> Result<OpenedDocument, Failure> {
        self.check(current)?;
        self.builds.idle()?;
        let opened = self.read(path, None)?;
        self.builds.reset(false);
        self.documents.retain(|id, _| *id == opened.id);
        self.project = None;
        Ok(opened)
    }

    fn read(&mut self, path: &Path, entry: Option<u32>) -> Result<OpenedDocument, Failure> {
        let file = DocumentFile::open(path)?;
        let document = file.document();
        let id = self.allocate()?;
        let opened = OpenedDocument {
            id,
            entry,
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            path: path.display().to_string(),
            text: document.text().to_owned(),
            line_ending: match document.line_ending() {
                LineEnding::Crlf => "CRLF",
                LineEnding::Lf => "LF",
            },
            has_bom: document.has_bom(),
            revision: file.saved_revision(),
        };
        self.cancel_navigation();
        self.documents.insert(id, OpenFile { entry, file });
        Ok(opened)
    }

    fn checked_file(&self, id: u32) -> Result<&OpenFile, Failure> {
        let open = self.documents.get(&id).ok_or_else(Failure::stale)?;
        if let Some(entry) = open.entry {
            self.project
                .as_ref()
                .ok_or_else(Failure::stale)?
                .path(entry)?;
        }
        Ok(open)
    }

    pub fn reload(&mut self, id: u32) -> Result<OpenedDocument, Failure> {
        self.builds.idle()?;
        let old = self.checked_file(id)?;
        let path = old.file.path().to_owned();
        let opened = self.read(&path, old.entry)?;
        self.builds.invalidate();
        if self.project.is_none() {
            self.builds.reset(false);
        }
        self.documents.remove(&id);
        Ok(opened)
    }

    pub fn save(&mut self, id: u32, revision: u64, text: &str) -> Result<u64, Failure> {
        self.checked_file(id)?;
        self.cancel_navigation();
        self.builds.invalidate();
        let file = &mut self.documents.get_mut(&id).ok_or_else(Failure::stale)?.file;
        if file.saved_revision() != revision {
            return Err(Failure::stale());
        }
        file.set_text(text).map_err(FileError::Format)?;
        Ok(file.save()?)
    }

    pub fn close(&mut self, id: u32) -> Result<(), Failure> {
        if self.project.is_none() {
            self.builds.idle()?;
            self.check(Some(id))?;
            self.builds.reset(false);
        }
        self.cancel_navigation();
        self.documents.remove(&id).ok_or_else(Failure::stale)?;
        Ok(())
    }

    pub fn finish_build(&mut self, job: &Job, attempt: Attempt) -> Result<Report, Failure> {
        self.builds.finish(job, attempt, self.project.as_ref())
    }

    pub fn start_build(
        &mut self,
        workspace: u32,
        main: Option<u32>,
        engine: Engine,
        revisions: &[(u32, u64)],
        trust: bool,
    ) -> Result<Job, Failure> {
        self.check(Some(workspace))?;
        self.builds.idle()?;
        if revisions.len() != self.documents.len() {
            return Err(Failure::stale());
        }
        for (&id, open) in &self.documents {
            if !revisions.contains(&(id, open.file.saved_revision())) {
                return Err(Failure::stale());
            }
            self.checked_file(id)?
                .file
                .verify_saved()
                .map_err(|error| {
                    let mut failure = Failure::from(error);
                    failure.document_id = Some(id);
                    failure
                })?;
        }
        let (root, path) = if let Some(project) = &self.project {
            let entry = project
                .main
                .ok_or_else(|| Failure::new("main", "Choose the main document in the sidebar."))?;
            if main != Some(entry) {
                return Err(Failure::stale());
            }
            let path = project.path(entry)?;
            // A closed main tab still needs file type and link validation.
            if !self.documents.values().any(|open| open.entry == main) {
                DocumentFile::open(path)?;
            }
            (project.root.clone(), path.to_owned())
        } else {
            if main.is_some() {
                return Err(Failure::stale());
            }
            let path = self.checked_file(workspace)?.file.path();
            (
                path.parent().ok_or_else(Failure::stale)?.to_owned(),
                path.to_owned(),
            )
        };
        let id = self.allocate()?;
        self.cancel_navigation();
        self.builds.begin(id, root, path, engine, trust)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn saves_only_the_active_revision_and_preserves_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Chapter α.tex");
        fs::write(&path, b"\xef\xbb\xbfIntro\r\n").unwrap();
        let mut session = Session::default();
        let doc = session.open(None, &path).unwrap();
        assert_eq!(doc.name, "Chapter α.tex");
        assert_eq!(doc.text, "Intro\n");
        assert!(doc.has_bom);
        assert_eq!(doc.line_ending, "CRLF");
        let revision = session.save(doc.id, doc.revision, "Edited\n").unwrap();
        assert!(revision > doc.revision);
        assert_eq!(
            session
                .save(doc.id, doc.revision, "Stale")
                .unwrap_err()
                .code,
            "stale"
        );
        assert_eq!(fs::read(path).unwrap(), b"\xef\xbb\xbfEdited\r\n");
    }

    #[test]
    fn failed_open_and_conflict_preserve_the_session_and_reloading_invalidates_old_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.tex");
        fs::write(&path, "Draft").unwrap();
        let mut session = Session::default();
        let old = session.open(None, &path).unwrap();
        assert!(
            session
                .open(Some(old.id), &dir.path().join("missing.tex"))
                .is_err()
        );
        fs::write(&path, "Other editor").unwrap();
        assert_eq!(
            session.save(old.id, 0, "My changes").unwrap_err().code,
            "conflict"
        );
        let new = session.reload(old.id).unwrap();
        assert_eq!(new.text, "Other editor");
        assert!(session.close(old.id).is_err());
        assert!(session.save(old.id, 0, "Stale").is_err());
        session.close(new.id).unwrap();
        assert!(session.save(new.id, 0, "Too late").is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "Other editor");
    }

    #[test]
    fn project_keeps_main_across_independent_saves_reloads_and_closes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Thesis α");
        fs::create_dir_all(root.join("parts")).unwrap();
        fs::write(root.join("main.tex"), "Main").unwrap();
        fs::write(root.join("parts/data.tex"), "Chapter\r\n").unwrap();
        fs::write(root.join("notes.bib"), "Bibliography").unwrap();
        fs::write(root.join("main.pdf"), "Ignored").unwrap();
        let mut s = Session::default();
        let project = s.open_project(None, &root).unwrap();
        let p = project.id;
        assert_eq!(project.files.len(), 3);
        assert_eq!(project.files[2].path, "parts/data.tex");
        assert!(!project.files[1].main_eligible);
        assert!(s.open_entry(p, 3).is_err());
        assert!(s.open_entry(p + 1, 0).is_err());
        let main = s.open_entry(p, 0).unwrap();
        assert_eq!(s.set_main(p, main.id).unwrap(), 0);
        let bib = s.open_entry(p, 1).unwrap();
        assert!(s.set_main(p, bib.id).is_err());
        let chapter = s.open_entry(p, 2).unwrap();
        assert!(s.open_entry(p, 2).is_err());
        assert_eq!(s.save(chapter.id, 0, "Edit\n").unwrap(), 1);
        assert_eq!(s.save(main.id, 0, "Revised").unwrap(), 1);
        s.close(main.id).unwrap();
        let reloaded = s.reload(chapter.id).unwrap();
        assert_eq!(reloaded.entry, Some(2));
        assert!(s.save(chapter.id, 1, "Stale").is_err());
        assert_eq!(s.project(p).unwrap().main, Some(0));
        assert_eq!(fs::read(root.join("parts/data.tex")).unwrap(), b"Edit\r\n");
        assert_eq!(fs::read(root.join("main.tex")).unwrap(), b"Revised");
        s.close_project(p).unwrap();
        assert!(s.save(reloaded.id, 0, "Late").is_err());
        assert!(s.open_entry(p, 0).is_err());
    }

    #[test]
    fn replacement_is_atomic_and_rejects_old_project_commands() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty");
        fs::create_dir(&empty).unwrap();
        fs::write(dir.path().join("a.tex"), "Original").unwrap();
        fs::write(dir.path().join("b.tex"), [0xff]).unwrap();
        let mut s = Session::default();
        let p = s.open_project(None, dir.path()).unwrap().id;
        let old = s.open_entry(p, 0).unwrap();
        assert!(s.open_entry(p, 1).is_err());
        assert!(s.open_project(Some(p), &empty).is_err());
        assert!(s.open(Some(p), &dir.path().join("bad.tex")).is_err());
        s.save(old.id, 0, "Still open").unwrap();
        let next = s.open_project(Some(p), dir.path()).unwrap().id;
        assert!(s.set_main(p, old.id).is_err());
        assert!(s.close_project(p).is_err());
        assert!(s.save(old.id, 1, "Late").is_err());
        assert_eq!(s.open_entry(next, 0).unwrap().text, "Still open");
    }

    #[test]
    fn catalog_excludes_generated_files_and_stops_at_hidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        let hidden = dir.path().join(".git");
        fs::create_dir(&hidden).unwrap();
        fs::write(hidden.join("private.tex"), "Private").unwrap();
        fs::write(dir.path().join("notes.aux"), "Generated").unwrap();
        let mut session = Session::default();
        assert_eq!(
            session.open_project(None, dir.path()).unwrap_err().code,
            "empty"
        );
        fs::write(dir.path().join("Chapter α.TeX"), "Text").unwrap();
        let project = session.open_project(None, dir.path()).unwrap();
        assert_eq!(project.files.len(), 1);
        assert!(project.files[0].main_eligible);
        let doc = session.open_entry(project.id, 0).unwrap();
        assert_eq!(doc.name, "Chapter α.TeX");
    }

    #[cfg(unix)]
    #[test]
    fn project_access_rejects_linked_and_redirected_directories() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let chapter = dir.path().join("parts");
        fs::create_dir(&chapter).unwrap();
        fs::write(chapter.join("data.tex"), "Original").unwrap();
        fs::write(other.path().join("data.tex"), "Outside").unwrap();
        symlink(other.path(), dir.path().join("linked")).unwrap();
        let mut session = Session::default();
        let project = session.open_project(None, dir.path()).unwrap();
        assert_eq!(project.files.len(), 1);
        let doc = session.open_entry(project.id, 0).unwrap();
        fs::rename(&chapter, dir.path().join("moved")).unwrap();
        symlink(other.path(), &chapter).unwrap();
        assert!(session.reload(doc.id).is_err());
        assert!(session.save(doc.id, 0, "Edit").is_err());
        session.close(doc.id).unwrap();
        assert!(session.open_entry(project.id, 0).is_err());
        assert_eq!(fs::read(other.path().join("data.tex")).unwrap(), b"Outside");
    }
}
