use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use texcraft_core::Sha256;
use texcraft_io::DocumentFile;

use crate::project::is_link;
use crate::session::Failure;

const SCHEMA_VERSION: u32 = 1;
const MAX_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_LISTED_ENTRIES: usize = 128;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RecoveryEntry {
    pub version: u32,
    pub path: PathBuf,
    pub project_root: Option<PathBuf>,
    pub name: String,
    pub display_path: String,
    pub base_sha256: String,
    pub text: String,
    pub saved_at_unix: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoverySummary {
    pub id: String,
    pub name: String,
    pub path: String,
    pub project_key: Option<String>,
    pub project_name: Option<String>,
    pub disk_changed: bool,
    pub missing: bool,
    pub saved_at: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct RecoveryStore {
    dir: PathBuf,
}

impl RecoveryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn save_draft(
        &self,
        path: &Path,
        project_root: Option<&Path>,
        name: String,
        display_path: String,
        base_text: &str,
        draft_text: &str,
    ) -> Result<(), Failure> {
        if draft_text == base_text {
            self.clear_path(path);
            return Ok(());
        }
        if draft_text.contains('\0') || draft_text.contains('\r') {
            return Err(Failure::new(
                "format",
                "Could not store recovery backup for invalid text.",
            ));
        }
        if draft_text.len() as u64 > MAX_ENTRY_BYTES {
            return Ok(());
        }
        self.ensure_dir()?;
        let entry = RecoveryEntry {
            version: SCHEMA_VERSION,
            path: path.to_owned(),
            project_root: project_root.map(Path::to_owned),
            name,
            display_path,
            base_sha256: sha256_hex(base_text.as_bytes()),
            text: draft_text.to_owned(),
            saved_at_unix: now_unix(),
        };
        let bytes = serde_json::to_vec(&entry)
            .map_err(|_| Failure::new("recovery", "Could not encode the recovery backup."))?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Ok(());
        }
        let target = self.entry_path(&entry_id(path));
        let write = || -> std::io::Result<()> {
            let mut staged = tempfile::NamedTempFile::new_in(&self.dir)?;
            staged.write_all(&bytes)?;
            staged.as_file().sync_all()?;
            staged.persist(&target).map_err(|err| err.error)?;
            Ok(())
        };
        write().map_err(|error| {
            Failure::new(
                "recovery",
                format!("Could not save a recovery backup. {error}"),
            )
        })
    }

    pub fn clear_path(&self, path: &Path) {
        let target = self.entry_path(&entry_id(path));
        let _ = fs::remove_file(target);
    }

    pub fn discard(&self, ids: &[String]) -> Result<(), Failure> {
        for id in ids {
            if !is_valid_id(id) {
                return Err(Failure::stale());
            }
            let target = self.entry_path(id);
            if let Ok(meta) = fs::symlink_metadata(&target)
                && meta.is_file()
                && !is_link(&meta)
            {
                let _ = fs::remove_file(&target);
            }
        }
        Ok(())
    }

    pub fn read_entry(&self, id: &str) -> Result<RecoveryEntry, Failure> {
        if !is_valid_id(id) {
            return Err(Failure::stale());
        }
        self.check_dir_not_link()?;
        let path = self.entry_path(id);
        read_entry_file(&path).ok_or_else(Failure::stale)
    }

    pub fn list(&self) -> Result<Vec<RecoverySummary>, Failure> {
        match fs::symlink_metadata(&self.dir) {
            Ok(meta) => {
                if !meta.is_dir() || is_link(&meta) {
                    return Ok(Vec::new());
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Ok(Vec::new()),
        }
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Ok(Vec::new());
        };
        let mut summaries = Vec::new();
        for item in entries.flatten().take(MAX_LISTED_ENTRIES) {
            let file_path = item.path();
            if file_path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = file_path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !is_valid_id(stem) {
                continue;
            }
            let Some(entry) = read_entry_file(&file_path) else {
                continue;
            };
            // Drop any draft whose saved file on disk already matches the draft text verbatim.
            let (disk_changed, missing) = match DocumentFile::open(&entry.path) {
                Ok(doc) => {
                    let current = doc.document().text();
                    if current == entry.text {
                        let _ = fs::remove_file(&file_path);
                        continue;
                    }
                    (sha256_hex(current.as_bytes()) != entry.base_sha256, false)
                }
                Err(_) => (false, true),
            };
            let project = entry.project_root.as_ref().and_then(|root| {
                let meta = fs::symlink_metadata(root).ok()?;
                if !meta.is_dir() || is_link(&meta) {
                    return None;
                }
                Some((
                    entry_id(root),
                    root.file_name()
                        .unwrap_or(root.as_os_str())
                        .to_string_lossy()
                        .into_owned(),
                ))
            });
            let (project_key, project_name) = match project {
                Some((key, name)) => (Some(key), Some(name)),
                None => (None, None),
            };
            summaries.push(RecoverySummary {
                id: stem.to_owned(),
                name: entry.name,
                path: entry.display_path,
                project_key,
                project_name,
                disk_changed,
                missing,
                saved_at: entry.saved_at_unix,
            });
        }
        summaries.sort_by(|a, b| {
            b.saved_at
                .cmp(&a.saved_at)
                .then_with(|| a.path.cmp(&b.path))
        });
        Ok(summaries)
    }

    pub fn export(&self, id: &str, destination: &Path) -> Result<(), Failure> {
        let entry = self.read_entry(id)?;
        let parent = destination.parent().ok_or_else(Failure::stale)?;
        let write = || -> std::io::Result<()> {
            let mut staged = tempfile::NamedTempFile::new_in(parent)?;
            staged.write_all(entry.text.as_bytes())?;
            staged.as_file().sync_all()?;
            staged
                .persist_noclobber(destination)
                .map_err(|err| err.error)?;
            Ok(())
        };
        write().map_err(|error| {
            Failure::new(
                "export",
                format!(
                    "Could not export the recovery copy. Choose a new filename in a writable folder. {error}"
                ),
            )
        })?;
        let _ = self.discard(&[id.to_owned()]);
        Ok(())
    }

    fn ensure_dir(&self) -> Result<(), Failure> {
        match fs::symlink_metadata(&self.dir) {
            Ok(meta) if meta.is_dir() && !is_link(&meta) => Ok(()),
            Ok(_) => Err(Failure::new(
                "recovery",
                "The recovery folder is unavailable.",
            )),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => fs::create_dir_all(&self.dir)
                .map_err(|error| {
                    Failure::new(
                        "recovery",
                        format!("Could not prepare the recovery folder. {error}"),
                    )
                }),
            Err(error) => Err(Failure::new(
                "recovery",
                format!("Could not access the recovery folder. {error}"),
            )),
        }
    }

    fn check_dir_not_link(&self) -> Result<(), Failure> {
        let meta = fs::symlink_metadata(&self.dir).map_err(|_| Failure::stale())?;
        if !meta.is_dir() || is_link(&meta) {
            return Err(Failure::stale());
        }
        Ok(())
    }

    fn entry_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finish()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn entry_id(path: &Path) -> String {
    sha256_hex(path.as_os_str().as_encoded_bytes())
}

fn is_valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn read_entry_file(path: &Path) -> Option<RecoveryEntry> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_link(&meta) || meta.len() > MAX_ENTRY_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_ENTRY_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_ENTRY_BYTES {
        return None;
    }
    let entry: RecoveryEntry = serde_json::from_slice(&bytes).ok()?;
    if entry.version != SCHEMA_VERSION || entry.text.contains('\0') || entry.text.contains('\r') {
        return None;
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_lists_prunes_exports_and_discards_recovery_drafts_safely() {
        let dir = tempfile::tempdir().unwrap();
        let store = RecoveryStore::new(dir.path().join("recovery"));
        let doc = dir.path().join("Chapter α.tex");
        fs::write(&doc, "Original text\n").unwrap();

        // Identical text produces no backup file.
        store
            .save_draft(
                &doc,
                None,
                "Chapter α.tex".into(),
                doc.display().to_string(),
                "Original text\n",
                "Original text\n",
            )
            .unwrap();
        assert!(store.list().unwrap().is_empty());

        // Unsaved draft is persisted outside the source folder without altering the original file.
        store
            .save_draft(
                &doc,
                None,
                "Chapter α.tex".into(),
                doc.display().to_string(),
                "Original text\n",
                "Recovered text\n",
            )
            .unwrap();
        assert_eq!(fs::read_to_string(&doc).unwrap(), "Original text\n");
        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(!list[0].disk_changed);
        assert!(!list[0].missing);

        // External disk edit is flagged without overwriting either copy.
        fs::write(&doc, "External edit\n").unwrap();
        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].disk_changed);

        // Exporting refuses to overwrite an existing file, writes to a new path, and cleans up.
        assert!(store.export(&list[0].id, &doc).is_err());
        let copy = dir.path().join("Recovered Copy.tex");
        store.export(&list[0].id, &copy).unwrap();
        assert_eq!(fs::read_to_string(&copy).unwrap(), "Recovered text\n");
        assert!(store.list().unwrap().is_empty());

        // When disk already contains the draft text, listing prunes the redundant backup.
        store
            .save_draft(
                &doc,
                None,
                "Chapter α.tex".into(),
                doc.display().to_string(),
                "External edit\n",
                "Saved before crash\n",
            )
            .unwrap();
        fs::write(&doc, "Saved before crash\n").unwrap();
        assert!(store.list().unwrap().is_empty());

        // Invalid recovery IDs are rejected before touching the filesystem.
        assert!(store.read_entry("../escape").is_err());
        assert!(store.discard(&["../escape".into()]).is_err());
    }

    #[test]
    fn marks_deleted_originals_missing_and_ignores_corrupt_entries() {
        let dir = tempfile::tempdir().unwrap();
        let store = RecoveryStore::new(dir.path().join("recovery"));
        let doc = dir.path().join("notes.tex");
        fs::write(&doc, "Draft\n").unwrap();
        store
            .save_draft(
                &doc,
                None,
                "notes.tex".into(),
                "notes.tex".into(),
                "Draft\n",
                "Unsaved edit\n",
            )
            .unwrap();
        fs::write(
            dir.path()
                .join("recovery")
                .join(format!("{}.json", "a".repeat(64))),
            "{not valid json",
        )
        .unwrap();
        fs::remove_file(&doc).unwrap();
        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].missing);
        assert!(!doc.exists());
        store.discard(&[list[0].id.clone()]).unwrap();
        assert!(store.list().unwrap().is_empty());
    }
}
