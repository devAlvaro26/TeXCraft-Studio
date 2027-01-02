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
pub(crate) const MAX_LISTED_ENTRIES: usize = 128;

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

impl RecoveryEntry {
    // DocumentFile always stores a canonical parent. A replacement link must
    // never redirect a restore or cause listing to prune an unrelated draft.
    pub fn has_original_parent(&self) -> bool {
        self.path.parent().is_some_and(|parent| {
            parent
                .canonicalize()
                .is_ok_and(|resolved| resolved == parent)
        })
    }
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
        display_path: String,
        base_sha256: &str,
        draft_text: &str,
        replace: bool,
    ) -> Result<(), Failure> {
        if draft_text.contains('\0') || draft_text.contains('\r') {
            return Err(Failure::new(
                "format",
                "Could not store recovery backup for invalid text.",
            ));
        }
        if draft_text.len() as u64 > MAX_ENTRY_BYTES {
            return Err(Failure::new(
                "recovery",
                "The recovery backup exceeds the 16 MiB limit. Save your changes manually.",
            ));
        }
        self.ensure_dir()?;
        let entry = RecoveryEntry {
            version: SCHEMA_VERSION,
            path: path.to_owned(),
            project_root: project_root.map(Path::to_owned),
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            display_path,
            base_sha256: base_sha256.to_owned(),
            text: draft_text.to_owned(),
            saved_at_unix: now_unix(),
        };
        let bytes = serde_json::to_vec(&entry)
            .map_err(|_| Failure::new("recovery", "Could not encode the recovery backup."))?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Err(Failure::new(
                "recovery",
                "The recovery backup exceeds the 16 MiB limit. Save your changes manually.",
            ));
        }
        let target = self.entry_path(&entry_id(path));
        let write = || -> std::io::Result<()> {
            let mut staged = tempfile::NamedTempFile::new_in(&self.dir)?;
            staged.write_all(&bytes)?;
            staged.as_file().sync_all()?;
            if replace {
                staged.persist(&target)
            } else {
                staged.persist_noclobber(&target)
            }
            .map_err(|err| err.error)?;
            Ok(())
        };
        write().map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                return Failure::new("recovery", "A previous backup already exists. Save your edits manually, then restore or discard the backup from the welcome screen.");
            }
            Failure::new("recovery", format!("Could not save a recovery backup. {error}"))
        })
    }

    pub fn clear_path(&self, path: &Path) {
        let _ = self.discard(&[entry_id(path)]);
    }

    pub fn discard(&self, ids: &[String]) -> Result<(), Failure> {
        if ids.iter().any(|id| !is_valid_id(id)) {
            return Err(Failure::stale());
        }
        self.check_dir_not_link()?;
        for id in ids {
            let target = self.entry_path(id);
            if let Err(error) = fs::remove_file(target)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                return Err(Failure::new(
                    "recovery",
                    format!("Could not discard the recovery backup. {error}"),
                ));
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
        for item in entries.flatten() {
            if summaries.len() >= MAX_LISTED_ENTRIES {
                break;
            }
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
            let (disk_changed, missing) = match entry
                .has_original_parent()
                .then(|| DocumentFile::open(&entry.path))
            {
                Some(Ok(doc)) => {
                    let current = doc.document().text();
                    if current == entry.text {
                        let _ = fs::remove_file(&file_path);
                        continue;
                    }
                    (sha256_hex(current.as_bytes()) != entry.base_sha256, false)
                }
                _ => (false, true),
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
                path: entry.display_path.trim_start_matches(r"\\?\").to_owned(),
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
    if entry.version != SCHEMA_VERSION
        || !entry.path.is_absolute()
        || entry.path.file_name()?.to_string_lossy() != entry.name
        || entry_id(&entry.path) != path.file_stem()?.to_str()?
        || entry
            .project_root
            .as_ref()
            .is_some_and(|root| !root.is_absolute() || !entry.path.starts_with(root))
        || !is_valid_id(&entry.base_sha256)
        || entry.text.contains('\0')
        || entry.text.contains('\r')
    {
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
        let doc = dir.path().canonicalize().unwrap().join("Chapter α.tex");
        fs::write(&doc, "Original text\n").unwrap();

        // Unsaved draft is persisted outside the source folder without altering the original file.
        store
            .save_draft(
                &doc,
                None,
                doc.display().to_string(),
                &sha256_hex(b"Original text\n"),
                "Recovered text\n",
                false,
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
                doc.display().to_string(),
                &sha256_hex(b"External edit\n"),
                "Saved before crash\n",
                false,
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
        let doc = dir.path().canonicalize().unwrap().join("notes.tex");
        fs::write(&doc, "Draft\n").unwrap();
        store
            .save_draft(
                &doc,
                None,
                "notes.tex".into(),
                &sha256_hex(b"Draft\n"),
                "Unsaved edit\n",
                false,
            )
            .unwrap();
        fs::write(
            dir.path()
                .join("recovery")
                .join(format!("{}.json", "a".repeat(64))),
            "{not valid json",
        )
        .unwrap();
        let original = entry_id(&doc);
        let renamed = "b".repeat(64);
        fs::copy(store.entry_path(&original), store.entry_path(&renamed)).unwrap();
        assert!(store.read_entry(&renamed).is_err());
        assert!(
            store
                .discard(&[original.clone(), "../escape".into()])
                .is_err()
        );
        assert!(store.read_entry(&original).is_ok());
        fs::remove_file(&doc).unwrap();
        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert!(list[0].missing);
        assert!(!doc.exists());
        store.discard(&[list[0].id.clone()]).unwrap();
        assert!(store.list().unwrap().is_empty());
    }
}
