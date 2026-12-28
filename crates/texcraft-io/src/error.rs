use std::{error::Error, fmt, io};

use texcraft_core::DocumentError;

/// The caller can distinguish a conflict from an I/O failure and offer
/// recovery choices without interpreting platform-specific error messages.
#[derive(Debug)]
pub enum FileError {
    Format(DocumentError),
    UnsupportedFile,
    MultipleLinks,
    ReadOnly,
    Conflict,
    SaveInProgress,
    WrongDocument,
    Access(io::Error),
    Stage(io::Error),
    Replace(io::Error),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(f),
            Self::UnsupportedFile => f.write_str("Open a regular file directly, without a link."),
            Self::MultipleLinks => {
                f.write_str("The file has multiple hard links. Save a copy instead.")
            }
            Self::ReadOnly => {
                f.write_str("The file is read-only. Save a copy or check its permissions.")
            }
            Self::Conflict => f.write_str(
                "The file changed or disappeared on disk. Review your edits before saving.",
            ),
            Self::SaveInProgress => f.write_str("A save is already pending for this document."),
            Self::WrongDocument => {
                f.write_str("This save belongs to a different document session.")
            }
            Self::Access(error) => write!(f, "Could not access the document. {error}"),
            Self::Stage(error) => write!(f, "Could not prepare the temporary file. {error}"),
            Self::Replace(error) => write!(f, "Could not replace the original file. {error}"),
        }
    }
}

impl Error for FileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::Access(error) | Self::Stage(error) | Self::Replace(error) => Some(error),
            _ => None,
        }
    }
}
