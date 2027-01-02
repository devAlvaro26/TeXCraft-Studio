//! Local file access for TeXCraft Studio documents.
//!
//! Use [`DocumentFile::save`] for a synchronous save. A desktop host can
//! instead move a [`SaveJob`] to a worker while the editor remains usable.
//!
//! ```
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! use texcraft_io::DocumentFile;
//!
//! # let directory = tempfile::tempdir()?;
//! # let path = directory.path().join("chapter.tex");
//! # std::fs::write(&path, "Draft\r\n")?;
//! let mut file = DocumentFile::open(&path)?;
//! file.set_text("First edit\n")?;
//! let job = file.prepare_save()?;
//! let worker = std::thread::spawn(move || job.write());
//! file.set_text("Second edit\n")?;
//! let receipt = worker.join().expect("save worker panicked")?;
//! assert_eq!(file.finish_save(receipt)?, 1);
//! assert!(file.is_dirty());
//! # assert_eq!(std::fs::read(path)?, b"First edit\r\n");
//! # Ok(())
//! # }
//! ```

mod disk;
mod error;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use disk::DiskVersion;
use texcraft_core::{Document, DocumentError};

pub use error::FileError;

/// A single open document. Only successful saves advance its disk version.
pub struct DocumentFile {
    path: PathBuf,
    document: Document,
    saved: Arc<DiskVersion>,
}

impl DocumentFile {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, FileError> {
        let path = disk::resolve(path.as_ref())?;
        let saved = DiskVersion::read(&path)?;
        let document = Document::from_bytes(&saved.bytes).map_err(FileError::Format)?;
        Ok(Self {
            path,
            document,
            saved: Arc::new(saved),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn set_text(&mut self, text: &str) -> Result<(), DocumentError> {
        self.document.set_text(text)
    }

    pub fn saved_revision(&self) -> u64 {
        self.saved.revision
    }

    /// Check the exact file and bytes before a build, without writing to disk.
    pub fn verify_saved(&self) -> Result<(), FileError> {
        if self.is_dirty() {
            return Err(FileError::Conflict);
        }
        self.saved.verify(&self.path)
    }

    pub fn is_dirty(&self) -> bool {
        self.document.revision() != self.saved_revision()
    }

    /// Commit a client snapshot, keeping the previous buffer and revision on failure.
    pub fn save_text(&mut self, text: &str) -> Result<u64, FileError> {
        let previous = self.document.clone();
        self.set_text(text).map_err(FileError::Format)?;
        self.save().inspect_err(|_| self.document = previous)
    }

    /// Synchronously save the current editor revision.
    pub fn save(&mut self) -> Result<u64, FileError> {
        let receipt = self.prepare_save()?.write()?;
        self.finish_save(receipt)
    }

    /// Capture the current revision for a worker. Editing can continue while
    /// the job runs. Dropping an unstarted job or a failed write allows retry.
    pub fn prepare_save(&mut self) -> Result<SaveJob, FileError> {
        // Only a job or its receipt can hold the second reference. Neither
        // is cloneable, so at most one save per session can be in flight.
        if Arc::strong_count(&self.saved) != 1 {
            return Err(FileError::SaveInProgress);
        }
        Ok(SaveJob {
            path: self.path.clone(),
            base: Arc::clone(&self.saved),
            bytes: self.document.to_bytes(),
            revision: self.document.revision(),
        })
    }

    /// Acknowledge only the revision written by this session's worker.
    pub fn finish_save(&mut self, receipt: SaveReceipt) -> Result<u64, FileError> {
        if !Arc::ptr_eq(&self.saved, &receipt.base) {
            return Err(FileError::WrongDocument);
        }
        self.saved = Arc::new(receipt.written);
        Ok(self.saved_revision())
    }
}

/// A single-use snapshot that can be sent to a blocking I/O worker.
#[must_use]
pub struct SaveJob {
    path: PathBuf,
    base: Arc<DiskVersion>,
    bytes: Vec<u8>,
    revision: u64,
}

impl SaveJob {
    pub fn write(self) -> Result<SaveReceipt, FileError> {
        let written = self.base.save(&self.path, self.bytes, self.revision)?;
        Ok(SaveReceipt {
            base: self.base,
            written,
        })
    }
}

/// Return this to the originating session, even if the buffer changed.
#[must_use = "call DocumentFile::finish_save to record the new disk version"]
pub struct SaveReceipt {
    base: Arc<DiskVersion>,
    written: DiskVersion,
}
