mod diagnostic;
pub(crate) mod process;
pub(crate) mod synctex;
pub(crate) use diagnostic::Target;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tempfile::TempDir;
use texcraft_core::{
    Distribution, Engine, FileDiagnostic, Sha256, fdb_source_dependencies, fdb_uses_makeindex,
    file_diagnostics, invalidate_fdb_dependencies, latexmk_env, latexmk_options, latexmk_rule_runs,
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
    incremental: bool,
    passes: u32,
    duration_ms: u64,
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum DependencyFingerprint {
    Content {
        len: u64,
        sha256: [u8; 32],
    },
    Large {
        len: u64,
        modified: Option<SystemTime>,
    },
}

struct BuildCache {
    directory: TempDir,
    root: PathBuf,
    main: PathBuf,
    engine: Engine,
    distribution: Distribution,
    dependencies: BTreeMap<String, DependencyFingerprint>,
}

const MAX_DATABASE_BYTES: u64 = 8 * 1024 * 1024;

impl BuildCache {
    fn new(
        root: PathBuf,
        main: PathBuf,
        engine: Engine,
        distribution: Distribution,
    ) -> io::Result<Self> {
        Ok(Self {
            directory: tempfile::Builder::new()
                .prefix("texcraft-cache-")
                .tempdir()?,
            root,
            main,
            engine,
            distribution,
            dependencies: BTreeMap::new(),
        })
    }

    fn matches(&self, root: &Path, main: &Path, engine: Engine) -> bool {
        self.root == root && self.main == main && self.engine == engine
    }

    fn prepare_incremental(&self, fdb_path: &Path) -> io::Result<()> {
        let fdb = read_bounded_utf8(fdb_path, MAX_DATABASE_BYTES).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "Invalid dependency database.")
        })?;
        let mut changed = Vec::new();
        for (dep, saved) in &self.dependencies {
            let current = diagnostic::source_path(&self.root, &self.main, Path::new(dep))
                .and_then(|resolved| fingerprint_file(&resolved));
            if current.as_ref() != Some(saved) {
                changed.push(dep.as_str());
            }
        }
        if !changed.is_empty() {
            let updated = invalidate_fdb_dependencies(&fdb, &changed);
            fs::write(fdb_path, updated)?;
        }
        Ok(())
    }

    fn refresh_dependencies(&mut self, fdb: &str) {
        let mut dependencies = BTreeMap::new();
        for dep in fdb_source_dependencies(fdb) {
            if let Some(resolved) = diagnostic::source_path(&self.root, &self.main, Path::new(&dep))
                && let Some(fingerprint) = fingerprint_file(&resolved)
            {
                dependencies.insert(dep, fingerprint);
            }
        }
        self.dependencies = dependencies;
    }
}

fn fingerprint_file(path: &Path) -> Option<DependencyFingerprint> {
    const HASH_LIMIT: u64 = 64 * 1024 * 1024;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || is_link(&meta) || path.canonicalize().ok()? != path {
        return None;
    }
    let len = meta.len();
    if len > HASH_LIMIT {
        return Some(DependencyFingerprint::Large {
            len,
            modified: meta.modified().ok(),
        });
    }
    let mut file = File::open(path).ok()?.take(len + 1);
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let read = file.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    if file.limit() != 1 {
        return None;
    }
    Some(DependencyFingerprint::Content {
        len,
        sha256: hasher.finish(),
    })
}

#[derive(Default)]
pub struct Builds {
    running: Option<(u32, Arc<AtomicBool>)>,
    last_pdf: Option<Arc<Output>>,
    last_failure: Option<TempDir>,
    cache: Option<BuildCache>,
    trusted: bool,
    current: bool,
}

impl Builds {
    #[cfg(test)]
    pub(super) fn cache_dir(&self) -> Option<&Path> {
        self.cache.as_ref().map(|cache| cache.directory.path())
    }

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
        self.cache = None;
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
        let cache = self
            .cache
            .take()
            .filter(|existing| existing.matches(&root, &main, engine));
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
            cache: Mutex::new(cache),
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
            cache,
            distribution,
            incremental,
            passes,
            duration_ms,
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
                self.cache = cache;
                ("success", "PDF ready".into())
            }
            Err(error) => {
                self.invalidate();
                self.last_failure = directory;
                // Keep an untouched cache if tool probing stopped before latexmk ran;
                // discard a cache that latexmk may have left partially written.
                self.cache = matches!(error, BuildError::Setup(_))
                    .then_some(cache)
                    .flatten();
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
            incremental,
            passes,
            duration_ms,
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
    cache: Mutex<Option<BuildCache>>,
    canceled: Arc<AtomicBool>,
}

pub struct Attempt {
    directory: Option<TempDir>,
    cache: Option<BuildCache>,
    distribution: Option<Distribution>,
    incremental: bool,
    passes: u32,
    duration_ms: u64,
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
        let started = Instant::now();
        let elapsed_ms = || started.elapsed().as_millis().min(u64::MAX as u128) as u64;
        let notify = |phase| {
            progress(Progress {
                build_id: self.id,
                phase,
            })
        };
        notify("checking");
        let warm_cache = self.cache.lock().ok().and_then(|mut slot| slot.take());
        let attempt_dir = match tempfile::Builder::new()
            .prefix("texcraft-attempt-")
            .tempdir()
        {
            Ok(dir) => dir,
            Err(error) => {
                return Attempt {
                    directory: None,
                    cache: warm_cache,
                    distribution: None,
                    incremental: false,
                    passes: 0,
                    duration_ms: elapsed_ms(),
                    result: Err(error.into()),
                    log: String::new(),
                };
            }
        };
        let logs_dir = attempt_dir.path();
        let mut supervisor = Supervisor {
            canceled: &self.canceled,
            deadline: Instant::now() + Duration::from_secs(180),
            directory: logs_dir,
            search: std::env::var_os("PATH").unwrap_or_default(),
        };
        let tools = match supervisor.check_tools(&self.root, self.engine) {
            Ok(tools) => tools,
            Err(error) => {
                let log = collect_attempt_logs(logs_dir);
                return Attempt {
                    directory: Some(attempt_dir),
                    cache: warm_cache,
                    distribution: None,
                    incremental: false,
                    passes: 0,
                    duration_ms: elapsed_ms(),
                    result: Err(error),
                    log,
                };
            }
        };
        let distribution = Some(tools.distribution);
        notify("compiling");

        let name = match self.main.file_name() {
            Some(name) => name,
            None => {
                let log = collect_attempt_logs(logs_dir);
                return Attempt {
                    directory: Some(attempt_dir),
                    cache: warm_cache,
                    distribution,
                    incremental: false,
                    passes: 0,
                    duration_ms: elapsed_ms(),
                    result: Err(BuildError::Setup("Choose the main document.".into())),
                    log,
                };
            }
        };
        let mut incremental = false;
        let active_cache = match warm_cache {
            Some(existing)
                if existing.distribution == tools.distribution
                    && existing
                        .prepare_incremental(
                            &existing
                                .directory
                                .path()
                                .join(name)
                                .with_extension("fdb_latexmk"),
                        )
                        .is_ok() =>
            {
                incremental = true;
                existing
            }
            _ => match BuildCache::new(
                self.root.clone(),
                self.main.clone(),
                self.engine,
                tools.distribution,
            ) {
                Ok(fresh) => fresh,
                Err(error) => {
                    let log = collect_attempt_logs(logs_dir);
                    return Attempt {
                        directory: Some(attempt_dir),
                        cache: None,
                        distribution,
                        incremental: false,
                        passes: 0,
                        duration_ms: elapsed_ms(),
                        result: Err(error.into()),
                        log,
                    };
                }
            },
        };

        let compile_result =
            self.compile(&supervisor, &tools, active_cache.directory.path(), logs_dir);
        let passes = count_rule_runs(&logs_dir.join("console.txt"));
        let mut log = collect_attempt_logs(logs_dir);

        match compile_result {
            Ok(cache_pdf) => {
                let mut cache = active_cache;
                let fdb_path = cache_pdf.with_extension("fdb_latexmk");
                let fdb = read_bounded_utf8(&fdb_path, MAX_DATABASE_BYTES);
                let uses_makeindex = match &fdb {
                    Some(contents) => {
                        cache.refresh_dependencies(contents);
                        fdb_uses_makeindex(contents)
                    }
                    None => true,
                };
                // Only use the main job's MakeIndex transcript when this build uses MakeIndex.
                let index = uses_makeindex
                    .then(|| cache_pdf.with_extension("ilg"))
                    .filter(|path| {
                        fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && !is_link(&m))
                    })
                    .and_then(|path| read_tail(&path).ok());
                if let Some(transcript) = &index {
                    log.push_str("\nMakeIndex transcript\n");
                    log.push_str(transcript);
                }
                let warnings = BuildWarnings {
                    unresolved_citation: first_unresolved_citation(
                        &cache_pdf.with_extension("log"),
                    ),
                    rejected_index_entries: index.as_deref().map_or(0, rejected_index_entries),
                };
                match publish_output(&cache_pdf) {
                    Ok((published_dir, published_pdf)) => Attempt {
                        directory: Some(published_dir),
                        cache: (fdb.is_some() && !cache.dependencies.is_empty()).then_some(cache),
                        distribution,
                        incremental,
                        passes,
                        duration_ms: elapsed_ms(),
                        result: Ok(Compiled {
                            pdf: published_pdf,
                            warnings,
                        }),
                        log,
                    },
                    Err(error) => Attempt {
                        directory: Some(attempt_dir),
                        cache: None,
                        distribution,
                        incremental,
                        passes,
                        duration_ms: elapsed_ms(),
                        result: Err(error),
                        log,
                    },
                }
            }
            Err(error) => Attempt {
                directory: Some(attempt_dir),
                cache: None,
                distribution,
                incremental,
                passes,
                duration_ms: elapsed_ms(),
                result: Err(error),
                log,
            },
        }
    }

    fn compile(
        &self,
        supervisor: &Supervisor,
        tools: &CheckedTools,
        out: &Path,
        logs_dir: &Path,
    ) -> Result<PathBuf, BuildError> {
        let name = self
            .main
            .file_name()
            .ok_or_else(|| BuildError::Setup("Choose the main document.".into()))?;
        let cwd = self
            .main
            .parent()
            .ok_or_else(|| BuildError::Setup("Choose a project folder.".into()))?;
        let command = build_command(&tools.latexmk, tools.distribution, self.engine, out, name);
        let status = supervisor.run(command, cwd, &logs_dir.join("console.txt"))?;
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

fn collect_attempt_logs(logs_dir: &Path) -> String {
    [
        "console.txt",
        "engine.txt",
        "perl.txt",
        "format.txt",
        "latexmk.txt",
    ]
    .iter()
    .filter_map(|file| read_tail(&logs_dir.join(file)).ok())
    .collect::<Vec<_>>()
    .join("\n")
}

fn read_bounded_bytes(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || is_link(&metadata) {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

fn read_bounded_utf8(path: &Path, limit: u64) -> Option<String> {
    let bytes = read_bounded_bytes(path, limit + 1)?;
    if bytes.len() as u64 > limit {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn count_rule_runs(console_path: &Path) -> u32 {
    read_bounded_bytes(console_path, 8 * 1024 * 1024).map_or(0, |bytes| {
        latexmk_rule_runs(&String::from_utf8_lossy(&bytes))
    })
}

/// Copy the validated PDF and its paired SyncTeX map into an immutable snapshot directory
/// so subsequent warm builds or failures cannot overwrite or truncate the published result.
fn publish_output(cache_pdf: &Path) -> Result<(TempDir, PathBuf), BuildError> {
    let dir = tempfile::Builder::new().prefix("texcraft-out-").tempdir()?;
    let pdf_name = cache_pdf
        .file_name()
        .ok_or_else(|| BuildError::Failed("The build produced no valid PDF.".into()))?;
    let published_pdf = dir.path().join(pdf_name);
    fs::copy(cache_pdf, &published_pdf)?;
    let cache_map = cache_pdf.with_extension("synctex.gz");
    if fs::symlink_metadata(&cache_map).is_ok_and(|meta| meta.is_file() && !is_link(&meta)) {
        fs::copy(&cache_map, published_pdf.with_extension("synctex.gz"))?;
    }
    Ok((dir, published_pdf))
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
