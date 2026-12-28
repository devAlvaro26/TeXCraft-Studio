//! Platform-independent LaTeX build policy and log parsing for TexCraft Studio.
//! The desktop host owns filesystem access, process execution and project trust.

mod diagnostics;
mod latexmk;

pub use diagnostics::{FileDiagnostic, file_diagnostics};
pub use latexmk::{Distribution, Engine, latexmk_options};
