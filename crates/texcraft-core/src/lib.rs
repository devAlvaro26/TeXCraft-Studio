//! Platform-independent document handling, LaTeX build policy, and log parsing.
//! The desktop host owns filesystem access, process execution and project trust.

mod diagnostics;
mod document;
mod incremental;
mod latexmk;
mod synctex;

pub use diagnostics::{
    FileDiagnostic, file_diagnostics, rejected_index_entries, undefined_citation,
};
pub use document::{Document, DocumentError, LineEnding};
pub use incremental::{
    Sha256, fdb_source_dependencies, fdb_uses_makeindex, invalidate_fdb_dependencies,
    latexmk_rule_runs,
};
pub use latexmk::{Distribution, Engine, latexmk_env, latexmk_options};
pub use synctex::{PdfPoint, synctex_edit, synctex_view};
