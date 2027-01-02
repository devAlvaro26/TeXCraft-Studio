pub mod navigation;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use texcraft_core::{Engine, LineEnding};
use texcraft_io::{DocumentFile, FileError};

use crate::build::{Attempt, Builds, Job, Report};
use crate::project::{OpenedProject, Project};
use crate::recovery::{MAX_LISTED_ENTRIES, RecoveryStore, RecoverySummary, sha256_hex};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredDocument {
    pub document: OpenedDocument,
    pub recovered_text: String,
    pub disk_changed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredWorkspace {
    pub project: Option<OpenedProject>,
    pub documents: Vec<RestoredDocument>,
}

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
    // A restored conflict keeps its original base even across an undo and redo.
    recovery_base: Option<String>,
    owns_draft: bool,
}

#[derive(Default)]
pub struct Session {
    pub builds: Builds,
    navigation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    recovery: Option<RecoveryStore>,
    next_id: u32,
    project: Option<Project>,
    documents: BTreeMap<u32, OpenFile>,
}

impl Session {
    pub fn set_recovery_dir(&mut self, dir: PathBuf) {
        self.recovery = Some(RecoveryStore::new(dir));
    }

    fn clear_recovery(&self, open: &OpenFile) {
        if open.owns_draft
            && let Some(store) = &self.recovery
        {
            store.clear_path(open.file.path());
        }
    }

    fn clear_open_recovery(&self) {
        for open in self.documents.values() {
            self.clear_recovery(open);
        }
    }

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
        self.clear_open_recovery();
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
        self.clear_open_recovery();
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
        self.clear_open_recovery();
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
        self.documents.insert(
            id,
            OpenFile {
                entry,
                file,
                recovery_base: None,
                owns_draft: false,
            },
        );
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
        self.clear_recovery(&self.documents[&id]);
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
        let open = self.documents.get_mut(&id).ok_or_else(Failure::stale)?;
        if open.file.saved_revision() != revision {
            return Err(Failure::stale());
        }
        let saved = open.file.save_text(text)?;
        open.recovery_base = None;
        if open.owns_draft
            && let Some(store) = &self.recovery
        {
            store.clear_path(open.file.path());
            open.owns_draft = false;
        }
        Ok(saved)
    }

    pub fn close(&mut self, id: u32) -> Result<(), Failure> {
        if self.project.is_none() {
            self.builds.idle()?;
            self.check(Some(id))?;
            self.builds.reset(false);
        }
        self.cancel_navigation();
        let removed = self.documents.remove(&id).ok_or_else(Failure::stale)?;
        self.clear_recovery(&removed);
        Ok(())
    }

    pub fn save_recovery_draft(
        &mut self,
        id: u32,
        revision: u64,
        text: &str,
    ) -> Result<(), Failure> {
        let Some(store) = &self.recovery else {
            return Ok(());
        };
        let open = self.documents.get_mut(&id).ok_or_else(Failure::stale)?;
        // Ignore a debounced draft whose base revision was already superseded by a save.
        if open.file.saved_revision() != revision {
            return Ok(());
        }
        let path = open.file.path();
        if open.file.document().text() == text {
            if open.owns_draft {
                store.clear_path(path);
                open.owns_draft = false;
            }
            return Ok(());
        }
        let base = open
            .recovery_base
            .clone()
            .unwrap_or_else(|| sha256_hex(open.file.document().text().as_bytes()));
        let project_root = self.project.as_ref().map(|project| project.root.as_path());
        let display_path = match (
            project_root,
            path.strip_prefix(project_root.unwrap_or(path)),
        ) {
            (Some(_), Ok(relative)) => relative
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
            _ => path.display().to_string(),
        };
        store.save_draft(
            path,
            project_root,
            display_path,
            &base,
            text,
            open.owns_draft,
        )?;
        open.owns_draft = true;
        open.recovery_base = Some(base);
        Ok(())
    }

    pub fn list_recovery(&self) -> Result<Vec<RecoverySummary>, Failure> {
        match &self.recovery {
            Some(store) => store.list(),
            None => Ok(Vec::new()),
        }
    }

    pub fn discard_recovery(&self, ids: &[String]) -> Result<(), Failure> {
        match &self.recovery {
            Some(store) => store.discard(ids),
            None => Ok(()),
        }
    }

    pub fn recovery_entry_name(&self, id: &str) -> Result<String, Failure> {
        let store = self.recovery.as_ref().ok_or_else(Failure::stale)?;
        Ok(store.read_entry(id)?.name)
    }

    pub fn export_recovery(&self, id: &str, destination: &Path) -> Result<(), Failure> {
        let store = self.recovery.as_ref().ok_or_else(Failure::stale)?;
        store.export(id, destination)
    }

    pub fn restore_recovery(
        &mut self,
        current: Option<u32>,
        ids: &[String],
    ) -> Result<RestoredWorkspace, Failure> {
        self.check(current)?;
        self.builds.idle()?;
        if current.is_some() || ids.is_empty() || ids.len() > MAX_LISTED_ENTRIES {
            return Err(Failure::stale());
        }
        // A failed read must leave the entire workspace and all drafts intact.
        let mut staged = Self {
            next_id: self.next_id,
            recovery: self.recovery.clone(),
            ..Self::default()
        };
        let restored = staged.read_recovery(ids)?;
        self.cancel_navigation();
        *self = staged;
        Ok(restored)
    }

    fn read_recovery(&mut self, ids: &[String]) -> Result<RestoredWorkspace, Failure> {
        let store = self.recovery.as_ref().ok_or_else(Failure::stale)?.clone();
        let mut opened_project = None;
        let mut documents = Vec::with_capacity(ids.len());
        for id in ids {
            let entry = store.read_entry(id)?;
            if !entry.has_original_parent() {
                return Err(Failure::new(
                    "recovery",
                    "The original folder has moved. Save a recovery copy instead.",
                ));
            }
            if documents.is_empty()
                && let Some(root) = &entry.project_root
            {
                let (project, opened) = Project::scan(self.allocate()?, root)?;
                self.project = Some(project);
                opened_project = Some(opened);
            }
            let document = match (&self.project, &entry.project_root) {
                (Some(project), Some(root)) if project.root == *root => {
                    let idx = project.entry_for(&entry.path).ok_or_else(|| {
                        Failure::new(
                            "recovery",
                            format!(
                                "Could not find {}. Save a recovery copy instead.",
                                entry.display_path
                            ),
                        )
                    })?;
                    self.open_entry(project.id, idx)?
                }
                (None, None) if ids.len() == 1 => self.open(None, &entry.path)?,
                _ => {
                    return Err(Failure::new(
                        "recovery",
                        "Restore one project or standalone document at a time.",
                    ));
                }
            };
            let disk_changed = sha256_hex(document.text.as_bytes()) != entry.base_sha256;
            let open = self
                .documents
                .get_mut(&document.id)
                .ok_or_else(Failure::stale)?;
            open.recovery_base = Some(entry.base_sha256);
            open.owns_draft = true;
            documents.push(RestoredDocument {
                document,
                recovered_text: entry.text,
                disk_changed,
            });
        }
        Ok(RestoredWorkspace {
            project: opened_project,
            documents,
        })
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

    #[test]
    fn recovery_uses_the_last_saved_text_after_a_failed_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("note.tex");
        fs::write(&path, "base").unwrap();
        let mut session = Session::default();
        session.set_recovery_dir(dir.path().join("recovery"));
        let doc = session.open(None, &path).unwrap();
        fs::write(&path, "external").unwrap();
        assert!(session.save(doc.id, doc.revision, "edit").is_err());
        session
            .save_recovery_draft(doc.id, doc.revision, "edit")
            .unwrap();
        let drafts = session.list_recovery().unwrap();
        assert_eq!(drafts.len(), 1);
        assert!(drafts[0].disk_changed);
        assert_eq!(session.documents[&doc.id].file.document().text(), "base");
        let mut session = Session::default();
        session.set_recovery_dir(dir.path().join("recovery"));
        let restored = session
            .restore_recovery(None, &[drafts[0].id.clone()])
            .unwrap();
        assert!(restored.documents[0].disk_changed);
        let doc = &restored.documents[0].document;
        session
            .save_recovery_draft(doc.id, doc.revision, "external")
            .unwrap();
        assert!(session.list_recovery().unwrap().is_empty());
        session
            .save_recovery_draft(doc.id, doc.revision, "second edit")
            .unwrap();
        assert!(session.list_recovery().unwrap()[0].disk_changed);
    }

    #[test]
    fn recovery_failure_leaves_the_welcome_screen_usable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("main.tex");
        fs::write(&path, "base").unwrap();
        let mut session = Session::default();
        session.set_recovery_dir(dir.path().join("recovery"));
        let project = session.open_project(None, dir.path()).unwrap();
        let doc = session.open_entry(project.id, 0).unwrap();
        session
            .save_recovery_draft(doc.id, doc.revision, "edit")
            .unwrap();
        let mut next = Session::default();
        next.set_recovery_dir(dir.path().join("recovery"));
        let id = next.list_recovery().unwrap().remove(0).id;
        fs::write(&path, [0xff]).unwrap();
        assert!(next.restore_recovery(None, &[id]).is_err());
        fs::write(&path, "base").unwrap();
        let reopened = next.open(None, &path).unwrap();
        assert!(
            next.save_recovery_draft(reopened.id, reopened.revision, "new draft")
                .is_err()
        );
        next.close(reopened.id).unwrap();
        assert_eq!(next.list_recovery().unwrap().len(), 1);
    }

    #[test]
    fn crash_recovery_restores_standalone_and_project_tabs_without_overwriting_disk() {
        let dir = tempfile::tempdir().unwrap();
        let recovery_dir = dir.path().join("app-data/recovery");
        let root = dir.path().join("Thesis α");
        fs::create_dir_all(root.join("parts")).unwrap();
        let main_path = root.join("main.tex");
        let chapter_path = root.join("parts/data.tex");
        fs::write(&main_path, "Main on disk\n").unwrap();
        fs::write(&chapter_path, "Chapter on disk\n").unwrap();

        // Session 1 edits two project tabs and crashes before saving.
        let mut s1 = Session::default();
        s1.set_recovery_dir(recovery_dir.clone());
        let project = s1.open_project(None, &root).unwrap();
        let main = s1.open_entry(project.id, 0).unwrap();
        let chapter = s1.open_entry(project.id, 1).unwrap();
        s1.save_recovery_draft(main.id, main.revision, "Recovered main\n")
            .unwrap();
        s1.save_recovery_draft(chapter.id, chapter.revision, "Recovered chapter\n")
            .unwrap();
        drop(s1);

        // Original files on disk remain completely untouched.
        assert_eq!(fs::read_to_string(&main_path).unwrap(), "Main on disk\n");
        assert_eq!(
            fs::read_to_string(&chapter_path).unwrap(),
            "Chapter on disk\n"
        );

        // External edit to chapter while app was closed.
        fs::write(&chapter_path, "Edited elsewhere\n").unwrap();

        // Session 2 starts up, finds both drafts, and restores them without trusting builds.
        let mut s2 = Session::default();
        s2.set_recovery_dir(recovery_dir.clone());
        let drafts = s2.list_recovery().unwrap();
        assert_eq!(drafts.len(), 2);
        let ids: Vec<_> = drafts.iter().map(|d| d.id.clone()).collect();
        let restored = s2.restore_recovery(None, &ids).unwrap();
        assert!(restored.project.is_some());
        assert_eq!(restored.documents.len(), 2);
        let restored_chapter = restored
            .documents
            .iter()
            .find(|doc| doc.document.name == "data.tex")
            .unwrap();
        assert_eq!(restored_chapter.recovered_text, "Recovered chapter\n");
        assert!(restored_chapter.disk_changed);
        assert_eq!(
            fs::read_to_string(&chapter_path).unwrap(),
            "Edited elsewhere\n"
        );

        // Saving the restored main tab clears only its recovery file; stale draft is ignored.
        let restored_main = restored
            .documents
            .iter()
            .find(|doc| doc.document.name == "main.tex")
            .unwrap();
        let new_rev = s2
            .save(
                restored_main.document.id,
                restored_main.document.revision,
                &restored_main.recovered_text,
            )
            .unwrap();
        assert!(new_rev > restored_main.document.revision);
        s2.save_recovery_draft(
            restored_main.document.id,
            restored_main.document.revision,
            "Stale draft\n",
        )
        .unwrap();
        assert_eq!(s2.list_recovery().unwrap().len(), 1);

        // Cleanly closing the project removes remaining recovery files.
        s2.close_project(restored.project.unwrap().id).unwrap();
        assert!(s2.list_recovery().unwrap().is_empty());

        // Standalone crash recovery also works end-to-end.
        let standalone_path = dir.path().join("notes.tex");
        fs::write(&standalone_path, "Saved note\n").unwrap();
        let mut s3 = Session::default();
        s3.set_recovery_dir(recovery_dir.clone());
        let doc = s3.open(None, &standalone_path).unwrap();
        s3.save_recovery_draft(doc.id, doc.revision, "Recovered note\n")
            .unwrap();
        drop(s3);

        let mut s4 = Session::default();
        s4.set_recovery_dir(recovery_dir);
        let drafts = s4.list_recovery().unwrap();
        assert_eq!(drafts.len(), 1);
        let restored = s4.restore_recovery(None, &[drafts[0].id.clone()]).unwrap();
        assert!(restored.project.is_none());
        assert_eq!(restored.documents.len(), 1);
        assert_eq!(restored.documents[0].recovered_text, "Recovered note\n");
        assert!(!restored.documents[0].disk_changed);
        assert_eq!(
            fs::read_to_string(&standalone_path).unwrap(),
            "Saved note\n"
        );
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
