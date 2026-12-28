/// The installed distribution determines which command-line flags are supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    MiKTeX,
    TeXLive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    PdfLaTeX,
    XeLaTeX,
    LuaLaTeX,
}

/// Fixed options for a non-interactive build of a trusted document.
///
/// The host must pass these as separate arguments and supply the validated
/// main file separately. Disabling rc files and shell escape is not a sandbox.
pub fn latexmk_options(distribution: Distribution, engine: Engine) -> Vec<&'static str> {
    let mode = match engine {
        Engine::PdfLaTeX => "-pdf",
        Engine::XeLaTeX => "-pdfxe",
        Engine::LuaLaTeX => "-pdflua",
    };
    let mut options = vec![
        "-norc",
        mode,
        "-interaction=nonstopmode",
        "-halt-on-error",
        "-synctex=1",
    ];
    match distribution {
        Distribution::MiKTeX => {
            options.extend([
                "-latexoption=-c-style-errors",
                "-latexoption=-disable-write18",
                "-latexoption=-disable-installer",
            ]);
            // MiKTeX wraps long absolute paths at 79 columns by default.
            // Its LuaTeX CLI does not offer these pdfTeX/XeTeX switches.
            if engine != Engine::LuaLaTeX {
                options.extend([
                    "-latexoption=-dont-parse-first-line",
                    "-latexoption=-max-print-line=4096",
                ]);
            }
        }
        Distribution::TeXLive => {
            options.extend(["-file-line-error", "-no-shell-escape"]);
            if engine != Engine::LuaLaTeX {
                options.push("-latexoption=-no-parse-first-line");
            }
        }
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_one_engine_and_requests_source_mapping() {
        for (engine, mode) in [
            (Engine::PdfLaTeX, "-pdf"),
            (Engine::XeLaTeX, "-pdfxe"),
            (Engine::LuaLaTeX, "-pdflua"),
        ] {
            for distro in [Distribution::MiKTeX, Distribution::TeXLive] {
                let options = latexmk_options(distro, engine);
                assert!(options.contains(&"-norc"));
                assert!(options.contains(&"-synctex=1"));
                assert!(options.contains(&"-interaction=nonstopmode"));
                let modes = options.iter().filter(|s| s.starts_with("-pdf"));
                assert!(modes.copied().eq([mode]));
            }
        }
    }

    #[test]
    fn uses_distribution_specific_restrictions() {
        let miktex = latexmk_options(Distribution::MiKTeX, Engine::PdfLaTeX);
        assert!(miktex.contains(&"-latexoption=-disable-installer"));
        assert!(miktex.contains(&"-latexoption=-disable-write18"));
        let texlive = latexmk_options(Distribution::TeXLive, Engine::PdfLaTeX);
        assert!(texlive.contains(&"-no-shell-escape"));
        assert!(!texlive.iter().any(|arg| arg.contains("disable-installer")));
    }

    #[test]
    fn skips_unsupported_options_for_luatex() {
        for distro in [Distribution::MiKTeX, Distribution::TeXLive] {
            for arg in latexmk_options(distro, Engine::LuaLaTeX) {
                assert!(!arg.contains("parse-first-line") && !arg.contains("max-print-line"));
            }
        }
    }
}
