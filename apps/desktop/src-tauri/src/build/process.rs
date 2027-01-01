use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use process_wrap::std::{CommandWrap, KillOnDrop};
use texcraft_core::{Distribution, Engine};

use super::{BuildError, read_tail};

pub(super) struct CheckedTools {
    pub latexmk: PathBuf,
    pub distribution: Distribution,
}

pub(super) struct DiscoveredTools {
    pub engine: PathBuf,
    pub kpsewhich: PathBuf,
    pub latexmk: PathBuf,
    pub perl: Option<PathBuf>,
    pub search: OsString,
}

pub(super) struct Supervisor<'a> {
    pub canceled: &'a AtomicBool,
    pub deadline: Instant,
    pub directory: &'a Path,
    pub search: OsString,
}

impl Supervisor<'_> {
    fn check(&self) -> Result<(), BuildError> {
        if self.canceled.load(Ordering::Acquire) {
            return Err(BuildError::Canceled);
        }
        if Instant::now() >= self.deadline {
            return Err(BuildError::Failed(
                "The build timed out. Check the log and retry.".into(),
            ));
        }
        Ok(())
    }

    pub fn run(
        &self,
        mut command: Command,
        cwd: &Path,
        log: &Path,
    ) -> Result<ExitStatus, BuildError> {
        self.check()?;
        // File handles keep both streams draining without buffering an entire log in memory.
        let output = File::create(log)?;
        command
            .current_dir(cwd)
            .env("PATH", &self.search)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output);
        let mut child = wrapped_command(command).spawn()?;
        loop {
            if let Err(reason) = self.check() {
                child.kill()?;
                return Err(reason);
            }
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    fn probe(
        &self,
        tool: &Path,
        args: &[&str],
        name: &str,
        hint: &dyn Fn() -> String,
    ) -> Result<String, BuildError> {
        let log = self.directory.join(name);
        let mut cmd = Command::new(tool);
        cmd.args(args);
        match self.run(cmd, self.directory, &log) {
            Ok(status) if status.success() => read_tail(&log).map_err(Into::into),
            Err(BuildError::Canceled) => Err(BuildError::Canceled),
            _ => Err(BuildError::Setup(hint())),
        }
    }

    pub fn check_tools(&mut self, root: &Path, engine: Engine) -> Result<CheckedTools, BuildError> {
        let tools = discover_tools(&self.search, root, engine)?;
        self.search = tools.search.clone();
        verify_profile(&tools, engine, |tool, args, name, hint| {
            self.probe(tool, args, name, hint)
        })
    }
}

pub(super) fn discover_tools(
    search: &OsStr,
    root: &Path,
    engine: Engine,
) -> Result<DiscoveredTools, BuildError> {
    let dirs = search_dirs(search, root);
    let engine_bin = find_tool(&dirs, root, engine.program())
        .ok_or_else(|| BuildError::Setup(missing_engine_hint(engine)))?;

    // Prefer the selected engine's directory for companion tools and child processes so
    // mixed MiKTeX/TeX Live PATH entries do not mix kpsewhich, latexmk, or drivers.
    let mut preferred = Vec::with_capacity(dirs.len() + 1);
    if let Some(dir) = engine_bin.parent() {
        preferred.push(dir.to_path_buf());
    }
    for dir in dirs {
        if !preferred.iter().any(|existing| existing == &dir) {
            preferred.push(dir);
        }
    }

    let kpsewhich = find_tool(&preferred, root, "kpsewhich")
        .ok_or_else(|| BuildError::Setup(missing_kpsewhich_hint(engine)))?;
    let latexmk = find_tool(&preferred, root, "latexmk")
        .ok_or_else(|| BuildError::Setup(missing_latexmk_hint(None)))?;
    let perl = find_tool(&preferred, root, "perl").or_else(|| bundled_perl(&preferred, root));

    // Append an optional Git for Windows Perl directory only for these child processes.
    let mut child_dirs = preferred;
    if let Some(perl_dir) = perl.as_deref().and_then(Path::parent)
        && !child_dirs.iter().any(|dir| dir == perl_dir)
    {
        child_dirs.push(perl_dir.to_path_buf());
    }
    let search = std::env::join_paths(&child_dirs).map_err(|_| {
        BuildError::Setup("Check the directories in PATH and restart TeXCraft Studio.".into())
    })?;

    Ok(DiscoveredTools {
        engine: engine_bin,
        kpsewhich,
        latexmk,
        perl,
        search,
    })
}

pub(super) fn verify_profile(
    tools: &DiscoveredTools,
    engine: Engine,
    mut probe: impl FnMut(&Path, &[&str], &str, &dyn Fn() -> String) -> Result<String, BuildError>,
) -> Result<CheckedTools, BuildError> {
    let engine_hint = || missing_engine_hint(engine);
    let version = probe(&tools.engine, &["--version"], "engine.txt", &engine_hint)?;
    let distribution = Distribution::detect(&version).ok_or_else(|| {
        BuildError::Setup(format!(
            "Unsupported TeX distribution for {}. Put MiKTeX or TeX Live first on PATH and restart TeXCraft Studio.",
            engine.label()
        ))
    })?;

    // MiKTeX's latexmk wrapper requires an external Perl on PATH (or bundled with Git).
    // TeX Live on Windows bundles its own Perl inside tlpkg/tlperl, verified by latexmk -norc -v.
    if distribution == Distribution::MiKTeX {
        let perl = tools
            .perl
            .as_deref()
            .ok_or_else(|| BuildError::Setup(missing_perl_hint()))?;
        probe(perl, &["-v"], "perl.txt", &missing_perl_hint)?;
    }

    let format_engine = format!("--engine={}", engine.format_engine());
    let format_hint = || missing_format_hint(distribution, engine);
    let format = probe(
        &tools.kpsewhich,
        &[&format_engine, engine.format_file()],
        "format.txt",
        &format_hint,
    )?;
    if !format
        .lines()
        .any(|line| line.trim().ends_with(engine.format_file()))
    {
        return Err(BuildError::Setup(format_hint()));
    }

    let latexmk_hint = || missing_latexmk_hint(Some(distribution));
    probe(
        &tools.latexmk,
        &["-norc", "-v"],
        "latexmk.txt",
        &latexmk_hint,
    )?;

    Ok(CheckedTools {
        latexmk: tools.latexmk.clone(),
        distribution,
    })
}

fn missing_engine_hint(engine: Engine) -> String {
    format!(
        "Install MiKTeX or TeX Live with {}, add its bin directory to PATH, and restart TeXCraft Studio.",
        engine.label()
    )
}

fn missing_kpsewhich_hint(engine: Engine) -> String {
    format!(
        "Install MiKTeX or TeX Live so kpsewhich and {} are available on PATH, then restart TeXCraft Studio.",
        engine.format_file()
    )
}

fn missing_perl_hint() -> String {
    "Perl is unavailable. Install Perl, add its bin directory to PATH, and restart TeXCraft Studio."
        .into()
}

fn missing_format_hint(distribution: Distribution, engine: Engine) -> String {
    let setup = match distribution {
        Distribution::MiKTeX => "MiKTeX Console",
        Distribution::TeXLive => "TeX Live",
    };
    format!(
        "Prepare {} in {} and check kpsewhich --engine={} {} before retrying.",
        engine.format_file(),
        setup,
        engine.format_engine(),
        engine.format_file()
    )
}

fn missing_latexmk_hint(distribution: Option<Distribution>) -> String {
    match distribution {
        Some(Distribution::MiKTeX) => {
            "Install latexmk in MiKTeX Console and check that latexmk -norc -v works. Restart TeXCraft Studio after changing PATH."
                .into()
        }
        Some(Distribution::TeXLive) => {
            "Install latexmk and Perl for TeX Live and check that latexmk -norc -v works. Restart TeXCraft Studio after changing PATH."
                .into()
        }
        None => {
            "Install latexmk in MiKTeX Console or TeX Live and check that latexmk -norc -v works. Restart TeXCraft Studio after changing PATH."
                .into()
        }
    }
}

pub(crate) fn wrapped_command(command: Command) -> CommandWrap {
    let mut wrapped = CommandWrap::from(command);
    #[cfg(windows)]
    {
        use process_wrap::std::{CreationFlags, JobObject};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        wrapped
            .wrap(CreationFlags(CREATE_NO_WINDOW))
            .wrap(JobObject);
    }
    #[cfg(unix)]
    wrapped.wrap(process_wrap::std::ProcessGroup::leader());
    wrapped.wrap(KillOnDrop);
    wrapped
}

pub(crate) fn local_tool(name: &str, root: &Path) -> Option<(PathBuf, OsString)> {
    let dirs = search_dirs(&std::env::var_os("PATH").unwrap_or_default(), root);
    Some((
        find_tool(&dirs, root, name)?,
        std::env::join_paths(dirs).ok()?,
    ))
}

fn outside(path: &Path, root: &Path) -> bool {
    path.canonicalize()
        .is_ok_and(|resolved| !resolved.starts_with(root))
}

fn search_dirs(search: &OsStr, root: &Path) -> Vec<PathBuf> {
    std::env::split_paths(search)
        .filter(|dir| dir.is_absolute() && outside(dir, root))
        .collect()
}

fn find_tool(dirs: &[PathBuf], root: &Path, name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    dirs.iter()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file() && outside(path, root))
}

#[cfg(windows)]
fn bundled_perl(dirs: &[PathBuf], root: &Path) -> Option<PathBuf> {
    let git = find_tool(dirs, root, "git")?;
    let tools = git.parent()?.parent()?.join("usr/bin");
    find_tool(&[tools], root, "perl")
}

#[cfg(not(windows))]
fn bundled_perl(_: &[PathBuf], _: &Path) -> Option<PathBuf> {
    None
}

impl From<io::Error> for BuildError {
    fn from(error: io::Error) -> Self {
        Self::Failed(format!("Could not run the local build. {error}"))
    }
}
