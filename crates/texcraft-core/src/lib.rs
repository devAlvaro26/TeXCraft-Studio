//! Platform-independent document handling, LaTeX build policy, and log parsing.
//! The desktop host owns filesystem access, process execution and project trust.

mod diagnostics;
mod document;
mod latexmk;

pub use diagnostics::{FileDiagnostic, file_diagnostics};
pub use document::{Document, DocumentError, LineEnding};
pub use latexmk::{Distribution, Engine, latexmk_options};
