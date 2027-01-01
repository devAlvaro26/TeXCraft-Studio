use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use process_wrap::std::{CommandWrap, KillOnDrop};

use super::{BuildError, read_tail};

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
        hint: &'static str,
    ) -> Result<String, BuildError> {
        let log = self.directory.join(name);
        let mut cmd = Command::new(tool);
        cmd.args(args);
        match self.run(cmd, self.directory, &log) {
            Ok(status) if status.success() => read_tail(&log).map_err(Into::into),
            Err(BuildError::Canceled) => Err(BuildError::Canceled),
            _ => Err(BuildError::Setup(hint)),
        }
    }

    pub fn check_tools(&mut self, root: &Path) -> Result<PathBuf, BuildError> {
        let dirs = search_dirs(&self.search, root);
        let find = |name| find_tool(&dirs, root, name);
        const ENGINE: &str = "Install MiKTeX with pdfLaTeX, add its bin directory to PATH, and restart TeXCraft Studio.";
        const PERL: &str = "Perl is unavailable. Install Perl, add its bin directory to PATH, and restart TeXCraft Studio.";
        const LATEXMK: &str = "Install latexmk in MiKTeX Console and check that latexmk -norc -v works. Restart TeXCraft Studio after changing PATH.";
        const FORMAT: &str = "Prepare pdflatex.fmt in MiKTeX Console and check kpsewhich --engine=pdftex pdflatex.fmt before retrying.";
        let engine = find("pdflatex").ok_or(BuildError::Setup(ENGINE))?;
        let locator = find("kpsewhich").ok_or(BuildError::Setup(FORMAT))?;
        let latexmk = find("latexmk").ok_or(BuildError::Setup(LATEXMK))?;
        let perl = find("perl")
            .or_else(|| bundled_perl(&dirs, root))
            .ok_or(BuildError::Setup(PERL))?;
        // Append an optional Git for Windows Perl directory only for these child processes.
        self.search = std::env::join_paths(dirs.iter().map(PathBuf::as_path).chain(perl.parent()))
            .map_err(|_| {
                BuildError::Setup("Check the directories in PATH and restart TeXCraft Studio.")
            })?;
        let version = self.probe(&engine, &["--version"], "engine.txt", ENGINE)?;
        if !version.contains("MiKTeX") {
            return Err(BuildError::Setup(
                "This build profile requires MiKTeX. Put MiKTeX first on PATH and restart TeXCraft Studio.",
            ));
        }
        self.probe(&perl, &["-v"], "perl.txt", PERL)?;
        let format = self.probe(
            &locator,
            &["--engine=pdftex", "pdflatex.fmt"],
            "format.txt",
            FORMAT,
        )?;
        if !format
            .lines()
            .any(|line| line.trim().ends_with("pdflatex.fmt"))
        {
            return Err(BuildError::Setup(FORMAT));
        }
        self.probe(&latexmk, &["-norc", "-v"], "latexmk.txt", LATEXMK)?;
        Ok(latexmk)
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
