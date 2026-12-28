use std::path::Path;

use serde::Serialize;
use texcraft_core::LineEnding;
use texcraft_io::{DocumentFile, FileError};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedDocument {
    id: u32,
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
}

impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    fn stale() -> Self {
        Self::new(
            "stale",
            "The active document changed. Reopen it and try again.",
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

#[derive(Default)]
pub struct Session {
    next_id: u32,
    file: Option<DocumentFile>,
}

impl Session {
    fn check(&self, id: Option<u32>) -> Result<(), Failure> {
        if self.file.as_ref().map(|_| self.next_id) != id {
            return Err(Failure::stale());
        }
        Ok(())
    }

    pub fn open(&mut self, current: Option<u32>, path: &Path) -> Result<OpenedDocument, Failure> {
        self.check(current)?;
        let file = DocumentFile::open(path)?;
        let document = file.document();
        let id = self.next_id.checked_add(1).ok_or_else(Failure::stale)?;
        let opened = OpenedDocument {
            id,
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
        // Keep the old session usable if the selection failed validation.
        self.file = Some(file);
        self.next_id = id;
        Ok(opened)
    }

    pub fn reload(&mut self, id: u32) -> Result<OpenedDocument, Failure> {
        self.check(Some(id))?;
        let path = self
            .file
            .as_ref()
            .ok_or_else(Failure::stale)?
            .path()
            .to_owned();
        self.open(Some(id), &path)
    }

    pub fn save(&mut self, id: u32, revision: u64, text: &str) -> Result<u64, Failure> {
        self.check(Some(id))?;
        let file = self.file.as_mut().ok_or_else(Failure::stale)?;
        if file.saved_revision() != revision {
            return Err(Failure::stale());
        }
        file.set_text(text).map_err(FileError::Format)?;
        Ok(file.save()?)
    }

    pub fn close(&mut self, id: u32) -> Result<(), Failure> {
        self.check(Some(id))?;
        self.file = None;
        Ok(())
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
}
