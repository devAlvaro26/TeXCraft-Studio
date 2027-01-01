use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use super::{Output, Supervisor, is_link, process, read_tail};
use crate::session::Failure;
use crate::session::navigation::Match;
use texcraft_core::{PdfPoint, synctex_edit, synctex_view};

pub enum Query {
    Source { path: std::path::PathBuf, line: u32 },
    Page(PdfPoint),
}

fn unavailable() -> Failure {
    Failure::new(
        "synctex",
        "No matching SyncTeX position. Try another line or point on the page.",
    )
}

impl Output {
    pub fn locate(&self, query: &Query, canceled: &AtomicBool) -> Result<Match, Failure> {
        let map = self.pdf.with_extension("synctex.gz");
        if !map
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && !is_link(&m))
            || self.open_pdf().is_err()
        {
            return Err(Failure::new(
                "synctex",
                "The SyncTeX map or PDF is missing. Compile again to restore navigation.",
            ));
        }
        let (tool, search) = process::local_tool("synctex", &self.root).ok_or_else(|| {
            Failure::new(
                "synctex",
                "Install SyncTeX with MiKTeX or TeX Live and add it to PATH to navigate the PDF.",
            )
        })?;
        let mut command = Command::new(tool);
        let pdf = self.pdf.to_str().ok_or_else(unavailable)?;
        match query {
            Query::Source { path, line } => {
                let input = path.to_str().ok_or_else(unavailable)?;
                #[cfg(windows)]
                let input = input.trim_start_matches(r"\\?\");
                command
                    .args(["view", "-i"])
                    .arg(format!("{line}:0:{input}"))
                    .arg("-o")
                    .arg(pdf);
            }
            Query::Page(PdfPoint { page, x, y }) => {
                command
                    .args(["edit", "-o"])
                    .arg(format!("{page}:{x:.6}:{y:.6}:{pdf}"));
            }
        }
        let dir = tempfile::tempdir().map_err(|_| unavailable())?;
        let supervisor = Supervisor {
            directory: dir.path(),
            canceled,
            search,
            deadline: Instant::now() + Duration::from_secs(8),
        };
        let log = dir.path().join("query.txt");
        let cwd = self.main.parent().ok_or_else(unavailable)?;
        if !supervisor
            .run(command, cwd, &log)
            .is_ok_and(|status| status.success())
        {
            return Err(unavailable());
        }
        let response = read_tail(&log).map_err(|_| unavailable())?;
        match query {
            Query::Source { .. } => {
                synctex_view(&response).map(|PdfPoint { page, x, y }| Match::Page { page, x, y })
            }
            Query::Page(_) => synctex_edit(&response).map(|(path, line)| Match::Source {
                path,
                line,
                character: 0,
            }),
        }
        .ok_or_else(unavailable)
    }
}
