mod diagnostic;
pub(crate) mod process;
pub(crate) mod synctex;
pub(crate) use diagnostic::Target;
#[cfg(test)]
mod tests;

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use texcraft_core::{
    Distribution, Engine, FileDiagnostic, file_diagnostics, latexmk_env, latexmk_options,
    rejected_index_entries, undefined_citation,
};

use crate::project::{Project, is_link};
use crate::session::Failure;
use diagnostic::Diagnostic;
use process::{CheckedTools, Supervisor};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildEngine {
    #[default]
    PdfLaTeX,
    XeLaTeX,
    LuaLaTeX,
}

impl From<BuildEngine> for Engine {
    fn from(engine: BuildEngine) -> Self {
        match engine {
            BuildEngine::PdfLaTeX => Self::PdfLaTeX,
            BuildEngine::XeLaTeX => Self::XeLaTeX,
            BuildEngine::LuaLaTeX => Self::LuaLaTeX,
        }
    }
}

impl From<Engine> for BuildEngine {
    fn from(engine: Engine) -> Self {
        match engine {
            Engine::PdfLaTeX => Self::PdfLaTeX,
            Engine::XeLaTeX => Self::XeLaTeX,
            Engine::LuaLaTeX => Self::LuaLaTeX,
        }
    }
}

#[derive(Debug)]
enum BuildError {
    Canceled,
    Setup(String),
    Failed(String),
    Diagnostics(Vec<FileDiagnostic>),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    build_id: u32,
    phase: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    status: &'static str,
    engine: BuildEngine,
    distribution: Option<&'static str>,
    message: String,
    log: String,
    pdf_id: Option<u32>,
    diagnostics: Vec<Diagnostic>,
    #[serde(flatten)]
    warnings: BuildWarnings,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct BuildWarnings {
    unresolved_citation: Option<String>,
    rejected_index_entries: u32,
}

pub struct Output {
    pub id: u32,
    _directory: TempDir,
    pub pdf: PathBuf,
    pub root: PathBuf,
    pub main: PathBuf,
}

impl Output {
    fn open_pdf(&self) -> io::Result<File> {
        let metadata = fs::symlink_metadata(&self.pdf)?;
        if !metadata.is_file() || is_link(&metadata) {
            return Err(io::Error::other("The PDF file changed."));
        }
        File::open(&self.pdf)
    }

    pub fn preview(&self) -> Result<Vec<u8>, Failure> {
        const LIMIT: u64 = 64 * 1024 * 1024;
        let unavailable = || Failure::new("preview", "Could not read the PDF. Compile again.");
        let mut bytes = Vec::new();
        let file = self.open_pdf().map_err(|_| unavailable())?;
        let too_large = || {
            Failure::new(
                "preview",
                "This PDF exceeds the 64 MiB preview limit. Export it to view it.",
            )
        };
        if file.metadata().map_err(|_| unavailable())?.len() > LIMIT {
            return Err(too_large());
        }
        file.take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| unavailable())?;
        if bytes.len() as u64 > LIMIT {
            return Err(too_large());
        }
        if !bytes.starts_with(b"%PDF-") {
            return Err(unavailable());
        }
        Ok(bytes)
    }

    pub fn export(&self, destination: &Path) -> Result<(), Failure> {
        if !destination
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            return Err(Failure::new("export", "Choose a filename ending in .pdf."));
        }
        let parent = destination.parent().ok_or_else(Failure::stale)?;
        let copy = || -> io::Result<()> {
            let mut file = tempfile::NamedTempFile::new_in(parent)?;
            io::copy(&mut self.open_pdf()?, &mut file)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(destination)?;
            Ok(())
        };
        copy().map_err(|e| {
            Failure::new(
                "export",
                format!(
                    "Could not export the PDF. Choose a new filename in a writable folder. {e}"
                ),
            )
        })
    }
}

#[derive(Default)]
pub struct Builds {
    running: Option<(u32, Arc<AtomicBool>)>,
    last_pdf: Option<Arc<Output>>,
    last_failure: Option<TempDir>,
    trusted: bool,
    current: bool,
}

impl Builds {
    pub fn shutdown(&mut self) {
        if let Some((_, flag)) = &self.running {
            flag.store(true, Ordering::Release);
        }
        self.reset(false);
    }

    pub fn idle(&self) -> Result<(), Failure> {
        if self.running.is_some() {
            return Err(Failure::new("busy", "Cancel the current build first."));
        }
        Ok(())
    }

    pub fn invalidate(&mut self) {
        self.current = false;
    }

    pub fn current_output(&self, id: u32) -> Result<Arc<Output>, Failure> {
        if !self.current || self.running.is_some() {
            return Err(Failure::new(
                "synctex",
                "Compile the current source before navigating.",
            ));
        }
        self.output(id)
    }

    pub fn reset(&mut self, keep_trust: bool) {
        self.invalidate();
        self.trusted &= keep_trust;
        self.last_pdf = None;
        self.last_failure = None;
    }

    pub fn begin(
        &mut self,
        id: u32,
        root: PathBuf,
        main: PathBuf,
        engine: Engine,
        trust: bool,
    ) -> Result<Job, Failure> {
        self.idle()?;
        if !self.trusted && !trust {
            return Err(Failure::new(
                "trust",
                "Confirm that you trust this project before compiling.",
            ));
        }
        validate_main(&main)?;
        // A save during this build invalidates its map even if the build succeeds.
        self.current = true;
        let canceled = Arc::new(AtomicBool::new(false));
        self.running = Some((id, canceled.clone()));
        self.trusted = true;
        Ok(Job {
            id,
            root,
            main,
            engine,
            canceled,
        })
    }

    pub fn cancel(&self, id: u32) -> Result<(), Failure> {
        let (_, flag) = self
            .running
            .as_ref()
            .filter(|(current, _)| *current == id)
            .ok_or_else(Failure::stale)?;
        flag.store(true, Ordering::Release);
        Ok(())
    }

    pub fn finish(
        &mut self,
        job: &Job,
        attempt: Attempt,
        project: Option<&Project>,
    ) -> Result<Report, Failure> {
        let id = job.id;
        let (_, flag) = self
            .running
            .take_if(|(current, _)| *current == id)
            .ok_or_else(Failure::stale)?;
        let Attempt {
            directory,
            distribution,
            result,
            log,
        } = attempt;
        let result = if flag.load(Ordering::Acquire) {
            Err(BuildError::Canceled)
        } else {
            result
        };
        self.last_failure = None;
        let mut diagnostics = Vec::new();
        let mut warnings = BuildWarnings::default();
        let (status, message) = match result {
            Ok(compiled) => {
                warnings = compiled.warnings;
                let output = Output {
                    id,
                    root: job.root.clone(),
                    main: job.main.clone(),
                    _directory: directory.ok_or_else(Failure::stale)?,
                    pdf: compiled.pdf,
                };
                self.last_pdf = Some(Arc::new(output));
                ("success", "PDF ready".into())
            }
            Err(error) => {
                self.invalidate();
                self.last_failure = directory;
                match error {
                    BuildError::Canceled => ("canceled", "Build canceled".into()),
                    BuildError::Setup(hint) => ("setup", hint),
                    BuildError::Failed(message) => ("failed", message),
                    BuildError::Diagnostics(errors) => {
                        diagnostics = errors
                            .into_iter()
                            .map(|error| Diagnostic::resolve(error, job, project))
                            .collect();
                        ("failed", "Compilation failed".into())
                    }
                }
            }
        };
        Ok(Report {
            status,
            engine: job.engine.into(),
            distribution: distribution.map(Distribution::label),
            message,
            log,
            diagnostics,
            warnings,
            pdf_id: self.last_pdf.as_ref().map(|p| p.id),
        })
    }

    pub fn output(&self, id: u32) -> Result<Arc<Output>, Failure> {
        self.last_pdf
            .as_ref()
            .filter(|out| out.id == id)
            .cloned()
            .ok_or_else(Failure::stale)
    }
}

pub struct Job {
    pub id: u32,
    root: PathBuf,
    main: PathBuf,
    engine: Engine,
    canceled: Arc<AtomicBool>,
}

pub struct Attempt {
    directory: Option<TempDir>,
    distribution: Option<Distribution>,
    result: Result<Compiled, BuildError>,
    log: String,
}

struct Compiled {
    pdf: PathBuf,
    warnings: BuildWarnings,
}

fn validate_main(path: &Path) -> Result<(), Failure> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "tex" | "ltx")
        || name.starts_with('-')
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-()".contains(c))
    {
        return Err(Failure::new(
            "main",
            "Choose a .tex or .ltx main file with letters, numbers, spaces, periods, underscores, parentheses, or hyphens. Avoid a leading hyphen.",
        ));
    }
    Ok(())
}

fn read_tail(path: &Path) -> io::Result<String> {
    const LIMIT: u64 = 48 * 1024;
    let mut file = File::open(path)?;
    let offset = file.metadata()?.len().saturating_sub(LIMIT);
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(LIMIT).read_to_end(&mut bytes)?;
    let prefix = if offset > 0 {
        "[Earlier output omitted]\n"
    } else {
        ""
    };
    Ok(format!("{prefix}{}", String::from_utf8_lossy(&bytes)))
}

impl Job {
    pub fn run(&self, progress: impl Fn(Progress)) -> Attempt {
        let notify = |phase| {
            progress(Progress {
                build_id: self.id,
                phase,
            })
        };
        notify("checking");
        let directory = match tempfile::Builder::new().prefix("texcraft-").tempdir() {
            Ok(dir) => dir,
            Err(error) => {
                return Attempt {
                    directory: None,
                    distribution: None,
                    result: Err(error.into()),
                    log: String::new(),
                };
            }
        };
        let out = directory.path();
        let mut supervisor = Supervisor {
            canceled: &self.canceled,
            deadline: Instant::now() + Duration::from_secs(180),
            directory: out,
            search: std::env::var_os("PATH").unwrap_or_default(),
        };
        let mut distribution = None;
        let result = supervisor
            .check_tools(&self.root, self.engine)
            .and_then(|tools| {
                distribution = Some(tools.distribution);
                notify("compiling");
                self.compile(&supervisor, &tools)
            });
        let mut log = [
            "console.txt",
            "engine.txt",
            "perl.txt",
            "format.txt",
            "latexmk.txt",
        ]
        .iter()
        .filter_map(|file| read_tail(&out.join(file)).ok())
        .collect::<Vec<_>>()
        .join("\n");
        // Only use the main job's transcript in this attempt's fresh output directory.
        let index = self
            .main
            .file_name()
            .map(|name| out.join(name).with_extension("ilg"))
            .filter(|path| fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_link(&m)))
            .and_then(|path| read_tail(&path).ok());
        if let Some(transcript) = &index {
            log.push_str("\nMakeIndex transcript\n");
            log.push_str(transcript);
        }
        let result = result.map(|pdf| Compiled {
            warnings: BuildWarnings {
                unresolved_citation: first_unresolved_citation(&pdf.with_extension("log")),
                rejected_index_entries: index.as_deref().map_or(0, rejected_index_entries),
            },
            pdf,
        });
        Attempt {
            directory: Some(directory),
            distribution,
            result,
            log,
        }
    }

    fn compile(
        &self,
        supervisor: &Supervisor,
        tools: &CheckedTools,
    ) -> Result<PathBuf, BuildError> {
        let out = supervisor.directory;
        let name = self
            .main
            .file_name()
            .ok_or_else(|| BuildError::Setup("Choose the main document.".into()))?;
        let cwd = self
            .main
            .parent()
            .ok_or_else(|| BuildError::Setup("Choose a project folder.".into()))?;
        let command = build_command(&tools.latexmk, tools.distribution, self.engine, out, name);
        let status = supervisor.run(command, cwd, &out.join("console.txt"))?;
        let pdf = out.join(name).with_extension("pdf");
        if !status.success() {
            let log = read_tail(&pdf.with_extension("log")).unwrap_or_default();
            let errors = file_diagnostics(&log);
            return Err(if errors.is_empty() {
                BuildError::Failed("Build failed. Check the build log for details.".into())
            } else {
                BuildError::Diagnostics(errors)
            });
        }
        let mut header = [0; 5];
        if !fs::symlink_metadata(&pdf).is_ok_and(|meta| meta.is_file() && !is_link(&meta))
            || File::open(&pdf)
                .and_then(|mut file| file.read_exact(&mut header))
                .is_err()
            || &header != b"%PDF-"
        {
            return Err(BuildError::Failed(
                "The build produced no valid PDF. Check the build log.".into(),
            ));
        }
        Ok(pdf)
    }
}

fn build_command(
    latexmk: &Path,
    distribution: Distribution,
    engine: Engine,
    out: &Path,
    name: &OsStr,
) -> Command {
    let mut command = Command::new(latexmk);
    command
        .args(latexmk_options(distribution, engine))
        .arg(format!(
            "-outdir={}",
            out.display().to_string().replace('\\', "/")
        ))
        .arg(name);
    for (key, value) in latexmk_env(distribution) {
        command.env(key, value);
    }
    command
}

// The console includes transient warnings from earlier passes. Scan the
// final engine log on the worker, including warnings before the display tail.
fn first_unresolved_citation(path: &Path) -> Option<String> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || is_link(&metadata) {
        return None;
    }
    let file = File::open(path).ok()?.take(8 * 1024 * 1024);
    for line in BufReader::new(file).split(b'\n') {
        let line = line.ok()?;
        if let Some(key) = undefined_citation(&String::from_utf8_lossy(&line)) {
            let mut short: String = key.chars().take(80).collect();
            if short.len() < key.len() {
                short.push('…');
            }
            return Some(short);
        }
    }
    None
}
