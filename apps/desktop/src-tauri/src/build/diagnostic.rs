use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use texcraft_core::FileDiagnostic;

use super::Job;
use crate::project::Project;

#[derive(Debug, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Target {
    Project { entry: u32 },
    Standalone,
}

#[derive(Debug, Serialize)]
pub(super) struct Diagnostic {
    pub file: String,
    pub line: u32,
    pub message: String,
    pub target: Option<Target>,
}

impl Target {
    pub fn resolve(
        root: &Path,
        main: &Path,
        path: &Path,
        project: Option<&Project>,
    ) -> Option<Self> {
        let path = source_path(root, main, path)?;
        match project {
            Some(project) => project
                .entry_for(&path)
                .map(|entry| Target::Project { entry }),
            None => (path == main).then_some(Target::Standalone),
        }
    }
}

impl Diagnostic {
    pub fn resolve(error: FileDiagnostic, job: &Job, project: Option<&Project>) -> Self {
        let target = Target::resolve(&job.root, &job.main, Path::new(&error.file), project);
        Self {
            file: error.file,
            line: error.line.get(),
            message: error.message,
            target,
        }
    }
}

// Compare names only. Never probe a path from TeX or guess from a filename suffix.
pub(super) fn source_path(root: &Path, main: &Path, reported: &Path) -> Option<PathBuf> {
    let (mut path, relative) = if reported.is_absolute() {
        // Canonical Windows paths use a verbatim prefix that MiKTeX usually omits.
        #[cfg(windows)]
        let display_root = Path::new(root.to_str()?.trim_start_matches(r"\\?\"));
        #[cfg(not(windows))]
        let display_root = root;

        let suffix = reported
            .strip_prefix(root)
            .or_else(|_| reported.strip_prefix(display_root))
            .ok()?;
        (root.to_owned(), suffix)
    } else {
        (main.parent()?.to_owned(), reported)
    };
    for part in relative.components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            Component::ParentDir if path != root => {
                path.pop();
            }
            _ => return None,
        }
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Builds;
    use std::fs;

    #[test]
    fn only_exact_catalog_paths_relative_to_the_main_or_absolute_are_clickable() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("Volume α")).unwrap();
        let main = root.join("Volume α/main.tex");
        fs::write(&main, "Main").unwrap();
        let chapter = root.join("First chapter.tex");
        fs::write(&chapter, "Data").unwrap();
        let (project, _) = Project::scan(1, &root).unwrap();
        let job = Builds::default()
            .begin(2, root, main, texcraft_core::Engine::PdfLaTeX, true)
            .unwrap();
        let resolve = |file: &str, project| {
            Diagnostic::resolve(
                FileDiagnostic {
                    file: file.into(),
                    line: 2.try_into().unwrap(),
                    message: "Missing $.".into(),
                },
                &job,
                project,
            )
            .target
        };
        let target = Some(Target::Project {
            entry: project.entry_for(&chapter).unwrap(),
        });
        assert_eq!(resolve("../First chapter.tex", Some(&project)), target);
        assert_eq!(resolve(chapter.to_str().unwrap(), Some(&project)), target);
        #[cfg(windows)]
        assert_eq!(
            resolve(
                &chapter
                    .to_str()
                    .unwrap()
                    .trim_start_matches(r"\\?\")
                    .replace('\\', "/"),
                Some(&project)
            ),
            target
        );
        for path in [
            "First chapter.tex",
            "../../First chapter.tex",
            "./missing.tex",
            "C:/elsewhere/main.tex",
            "//server/share/main.tex",
            "main.tex:stream",
        ] {
            assert_eq!(resolve(path, Some(&project)), None, "{path}");
        }
        assert_eq!(resolve("./main.tex", None), Some(Target::Standalone));
        assert_eq!(resolve("../First chapter.tex", None), None);
    }
}
