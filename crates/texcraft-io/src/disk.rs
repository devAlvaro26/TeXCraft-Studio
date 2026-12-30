use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use tempfile::NamedTempFile;

use crate::FileError;

/// Resolve the parent once so a new working directory or a retargeted
/// directory alias cannot redirect subsequent saves. Keep the leaf intact
/// for symlink checks, even on the first open.
pub(super) fn resolve(path: &Path) -> Result<PathBuf, FileError> {
    let path = std::path::absolute(path).map_err(FileError::Access)?;
    let name = path.file_name().ok_or(FileError::UnsupportedFile)?;
    #[cfg(windows)]
    if name.as_encoded_bytes().contains(&b':') {
        return Err(FileError::UnsupportedFile); // NTFS alternate data stream
    }
    let parent = path.parent().ok_or(FileError::UnsupportedFile)?;
    Ok(parent.canonicalize().map_err(FileError::Access)?.join(name))
}

fn regular_file(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_file()
}

fn open_file(path: &Path, writing: bool) -> Result<File, FileError> {
    let metadata = fs::symlink_metadata(path).map_err(FileError::Access)?;
    if !regular_file(&metadata) {
        return Err(FileError::UnsupportedFile);
    }
    if writing && metadata.permissions().readonly() {
        return Err(FileError::ReadOnly);
    }
    // Require write access to the original even when the directory alone
    // would allow replacing it. Never truncate the original.
    let mut options = File::options();
    options.read(true).write(writing);
    #[cfg(windows)]
    if writing {
        use std::os::windows::fs::OpenOptionsExt;
        // Share reads only while staging and verifying the target.
        options.share_mode(0x1);
    }
    let file = options.open(path).map_err(FileError::Access)?;
    #[cfg(unix)]
    if writing {
        file.try_lock()
            .map_err(|error| FileError::Access(error.into()))?;
    }
    Ok(file)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileId(u64, u64);

#[cfg(windows)]
fn identify(file: &File) -> Result<FileId, FileError> {
    let info = winapi_util::file::information(file).map_err(FileError::Access)?;
    if info.number_of_links() > 1 {
        return Err(FileError::MultipleLinks);
    }
    Ok(FileId(info.volume_serial_number(), info.file_index()))
}

#[cfg(unix)]
fn identify(file: &File) -> Result<FileId, FileError> {
    use std::os::unix::fs::MetadataExt;
    let info = file.metadata().map_err(FileError::Access)?;
    if info.nlink() > 1 {
        return Err(FileError::MultipleLinks);
    }
    Ok(FileId(info.dev(), info.ino()))
}

pub(super) struct DiskVersion {
    id: FileId,
    pub(super) bytes: Vec<u8>,
    pub(super) revision: u64,
}

impl DiskVersion {
    pub(super) fn read(path: &Path) -> Result<Self, FileError> {
        let mut file = open_file(path, false)?;
        let id = identify(&file)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(FileError::Access)?;
        Ok(Self {
            id,
            bytes,
            revision: 0,
        })
    }

    pub(super) fn verify(&self, path: &Path) -> Result<(), FileError> {
        let current = Self::read(path).map_err(missing_is_conflict)?;
        if current.id != self.id || current.bytes != self.bytes {
            return Err(FileError::Conflict);
        }
        Ok(())
    }

    pub(super) fn save(
        &self,
        path: &Path,
        bytes: Vec<u8>,
        revision: u64,
    ) -> Result<Self, FileError> {
        if bytes == self.bytes {
            self.verify(path)?;
            return Ok(Self {
                id: self.id,
                bytes,
                revision,
            });
        }

        let original = open_file(path, true).map_err(missing_is_conflict)?;
        if identify(&original)? != self.id {
            return Err(FileError::Conflict);
        }
        let parent = path.parent().ok_or(FileError::UnsupportedFile)?;
        let mut temp = NamedTempFile::new_in(parent).map_err(FileError::Stage)?;
        temp.write_all(&bytes).map_err(FileError::Stage)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = original
                .metadata()
                .map_err(FileError::Access)?
                .permissions()
                .mode();
            temp.as_file()
                .set_permissions(fs::Permissions::from_mode(mode & 0o777))
                .map_err(FileError::Stage)?;
        }
        temp.as_file().sync_all().map_err(FileError::Stage)?;
        let id = identify(temp.as_file())?;

        // Reopen the path after staging to detect replacements as well as
        // in-place edits. Do all fallible bookkeeping before the commit.
        self.verify(path)?;
        // Windows requires closing our target handle before replacing it.
        // On Unix, keep the advisory lock through the rename.
        #[cfg(windows)]
        drop(original);
        temp.persist(path)
            .map_err(|error| FileError::Replace(error.error))?;
        Ok(Self {
            id,
            bytes,
            revision,
        })
    }
}

fn missing_is_conflict(error: FileError) -> FileError {
    match error {
        FileError::Access(e) if e.kind() == io::ErrorKind::NotFound => FileError::Conflict,
        other => other,
    }
}
