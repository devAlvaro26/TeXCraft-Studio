use std::fs;
use std::path::{Path, PathBuf};

use tempfile::{Builder, TempDir};
use texcraft_core::DocumentError;
use texcraft_io::{DocumentFile, FileError};

fn fixture(bytes: &[u8]) -> (TempDir, PathBuf) {
    let dir = Builder::new().prefix("TexCraft résumé ").tempdir().unwrap();
    let path = dir.path().join("Chapter α.tex");
    fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn assert_only_original(dir: &TempDir, path: &Path, bytes: &[u8]) {
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn open_edit_save_and_reopen_preserves_format_in_a_unicode_path() {
    let input = b"\xef\xbb\xbfFirst\r\nSecond\r\n";
    let (dir, path) = fixture(input);
    let mut file = DocumentFile::open(&path).unwrap();
    assert!(!file.is_dirty());
    assert_eq!(file.document().text(), "First\nSecond\n");
    assert_eq!(file.save().unwrap(), 0);
    assert_only_original(&dir, &path, input);

    file.set_text("First\nThird\n").unwrap();
    assert_eq!(file.save().unwrap(), 1);
    assert!(!file.is_dirty());
    assert_only_original(&dir, &path, b"\xef\xbb\xbfFirst\r\nThird\r\n");
    let reopened = DocumentFile::open(&path).unwrap();
    assert_eq!(reopened.document().text(), "First\nThird\n");
}

#[test]
fn unsupported_documents_fail_before_any_write() {
    for (input, reason) in [
        (&b"\xff\xfe"[..], DocumentError::InvalidUtf8),
        (b"one\ntwo\r\n", DocumentError::MixedLineEndings),
    ] {
        let (dir, path) = fixture(input);
        assert!(matches!(DocumentFile::open(&path), Err(FileError::Format(e)) if e == reason));
        assert_only_original(&dir, &path, input);
    }
}

#[test]
fn completing_revision_seven_keeps_revision_eight_pending() {
    let (_dir, path) = fixture(b"zero");
    let mut file = DocumentFile::open(&path).unwrap();
    for revision in 1..=7 {
        file.set_text(&revision.to_string()).unwrap();
    }
    let job = file.prepare_save().unwrap();
    file.set_text("8").unwrap();
    assert!(matches!(
        file.prepare_save(),
        Err(FileError::SaveInProgress)
    ));
    let receipt = std::thread::spawn(move || job.write())
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(file.finish_save(receipt).unwrap(), 7);
    assert_eq!(file.saved_revision(), 7);
    assert_eq!(file.document().revision(), 8);
    assert_eq!(file.document().text(), "8");
    assert!(file.is_dirty());
    assert_eq!(fs::read(&path).unwrap(), b"7");
    assert_eq!(file.save().unwrap(), 8);
    assert_eq!(fs::read(&path).unwrap(), b"8");
    assert!(!file.is_dirty());
}

#[test]
fn canceled_jobs_release_the_save_slot_and_receipts_are_bound_to_their_session() {
    let (_a, path) = fixture(b"one");
    let (_b, other) = fixture(b"one");
    let mut first = DocumentFile::open(&path).unwrap();
    let mut second = DocumentFile::open(&other).unwrap();
    first.set_text("two").unwrap();
    second.set_text("three").unwrap();
    drop(first.prepare_save().unwrap());
    let receipt = first.prepare_save().unwrap().write().unwrap();
    assert!(matches!(
        second.finish_save(receipt),
        Err(FileError::WrongDocument)
    ));
    assert!(second.is_dirty());
    assert_eq!(fs::read(other).unwrap(), b"one");
}

#[test]
fn external_same_size_edit_after_preparation_is_a_conflict_even_with_old_timestamp() {
    let (dir, path) = fixture(b"first");
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local").unwrap();
    let job = file.prepare_save().unwrap();
    fs::write(&path, b"other").unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert!(matches!(job.write(), Err(FileError::Conflict)));
    assert!(matches!(file.save(), Err(FileError::Conflict)));
    assert_eq!(file.document().text(), "local");
    assert!(file.is_dirty());
    assert_only_original(&dir, &path, b"other");
}

#[test]
fn another_process_can_change_the_file_without_losing_its_edits() {
    let (dir, path) = fixture(b"original\n");
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("unsaved").unwrap();
    // Let a real child process append to the fixture through its stdout.
    let output = fs::File::options().append(true).open(&path).unwrap();
    let status = std::process::Command::new(env!("CARGO"))
        .arg("--version")
        .stdout(output)
        .status()
        .unwrap();
    assert!(status.success());
    let external = fs::read(&path).unwrap();
    assert!(external.len() > b"original\n".len());
    assert!(matches!(file.save(), Err(FileError::Conflict)));
    assert_only_original(&dir, &path, &external);
    assert_eq!(file.document().text(), "unsaved");
}

#[test]
fn a_clean_buffer_still_checks_the_disk_without_rewriting_it() {
    let (dir, path) = fixture(b"original");
    let mut first = DocumentFile::open(&path).unwrap();
    let mut second = DocumentFile::open(&path).unwrap();
    first.save().unwrap();
    // The second session still owns the same file identity after a no-op save.
    second.set_text("another session").unwrap();
    second.save().unwrap();
    assert!(matches!(first.save(), Err(FileError::Conflict)));
    assert_only_original(&dir, &path, b"another session");
}

#[test]
fn deleted_or_replaced_files_are_never_silently_recreated_or_overwritten() {
    let (dir, path) = fixture(b"original");
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local").unwrap();
    fs::rename(&path, dir.path().join("moved.tex")).unwrap();
    assert!(matches!(file.save(), Err(FileError::Conflict)));
    assert!(!path.exists());
    fs::write(&path, b"original").unwrap();
    assert!(matches!(file.save(), Err(FileError::Conflict)));
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert!(file.is_dirty());
}

#[test]
fn read_only_files_are_readable_but_saving_preserves_both_versions() {
    let (dir, path) = fixture(b"original");
    let permissions = fs::metadata(&path).unwrap().permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local changes").unwrap();
    let result = file.save();
    fs::set_permissions(&path, permissions).unwrap();
    assert!(matches!(result, Err(FileError::ReadOnly)));
    assert!(file.is_dirty());
    assert_only_original(&dir, &path, b"original");
    file.save().unwrap();
    assert_only_original(&dir, &path, b"local changes");
}

#[test]
fn a_new_hard_link_prevents_replacement() {
    let (dir, path) = fixture(b"original");
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local").unwrap();
    let alias = dir.path().join("linked.tex");
    fs::hard_link(&path, &alias).unwrap();
    assert!(matches!(
        DocumentFile::open(&alias),
        Err(FileError::MultipleLinks)
    ));
    assert!(matches!(file.save(), Err(FileError::MultipleLinks)));
    assert_eq!(fs::read(path).unwrap(), b"original");
    assert_eq!(fs::read(alias).unwrap(), b"original");
}

#[test]
fn directories_are_rejected_without_attempting_to_read_their_contents() {
    let (dir, _) = fixture(b"original");
    assert!(matches!(
        DocumentFile::open(dir.path()),
        Err(FileError::UnsupportedFile)
    ));
}

#[cfg(windows)]
#[test]
fn windows_sharing_violation_on_replace_is_recoverable() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, path) = fixture(b"original");
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local").unwrap();
    // Share reads and writes but deny deletion/rename, like a locked preview.
    let lock = fs::File::options()
        .read(true)
        .share_mode(3)
        .open(&path)
        .unwrap();
    let error = file.save().unwrap_err();
    assert!(matches!(error, FileError::Replace(_)), "{error}");
    assert_only_original(&dir, &path, b"original");
    assert!(file.is_dirty());
    drop(lock);
    file.save().unwrap();
    assert_only_original(&dir, &path, b"local");
}

#[cfg(unix)]
#[test]
fn unix_mode_is_preserved_and_symlinks_are_rejected() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (dir, path) = fixture(b"original");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let mut file = DocumentFile::open(&path).unwrap();
    file.set_text("local").unwrap();
    file.save().unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );
    let link = dir.path().join("alias.tex");
    symlink(&path, &link).unwrap();
    assert!(matches!(
        DocumentFile::open(link),
        Err(FileError::UnsupportedFile)
    ));
}
