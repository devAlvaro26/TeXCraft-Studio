/// The installed distribution determines which command-line flags are supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribution {
    MiKTeX,
    TeXLive,
}

impl Distribution {
    /// Identify the TeX distribution from an engine's `--version` output.
    pub fn detect(version: &str) -> Option<Self> {
        if version.contains("MiKTeX") {
            Some(Self::MiKTeX)
        } else if version.contains("TeX Live") {
            Some(Self::TeXLive)
        } else {
            None
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::MiKTeX => "MiKTeX",
            Self::TeXLive => "TeX Live",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    #[default]
    PdfLaTeX,
    XeLaTeX,
    LuaLaTeX,
}

impl Engine {
    pub const fn label(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdfLaTeX",
            Self::XeLaTeX => "XeLaTeX",
            Self::LuaLaTeX => "LuaLaTeX",
        }
    }

    pub const fn program(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdflatex",
            Self::XeLaTeX => "xelatex",
            Self::LuaLaTeX => "lualatex",
        }
    }

    pub const fn format_engine(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdftex",
            Self::XeLaTeX => "xetex",
            Self::LuaLaTeX => "luahbtex",
        }
    }

    pub const fn format_file(self) -> &'static str {
        match self {
            Self::PdfLaTeX => "pdflatex.fmt",
            Self::XeLaTeX => "xelatex.fmt",
            Self::LuaLaTeX => "lualatex.fmt",
        }
    }

    pub fn from_program(name: &str) -> Option<Self> {
        match name {
            "pdflatex" => Some(Self::PdfLaTeX),
            "xelatex" => Some(Self::XeLaTeX),
            "lualatex" => Some(Self::LuaLaTeX),
            _ => None,
        }
    }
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

/// Environment overrides paired with `latexmk_options` for this distribution.
pub fn latexmk_env(distribution: Distribution) -> &'static [(&'static str, &'static str)] {
    match distribution {
        Distribution::MiKTeX => &[],
        // TeX Live Web2C engines read max_print_line from texmf.cnf or the environment
        // rather than a command-line switch. Keeping diagnostic paths unwrapped avoids
        // breaking long file names or single-line warnings at 79 columns.
        Distribution::TeXLive => &[("max_print_line", "4096")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_pdflatex_and_maps_engine_programs_and_formats() {
        assert_eq!(Engine::default(), Engine::PdfLaTeX);
        for (engine, program, label, format_engine, format_file) in [
            (
                Engine::PdfLaTeX,
                "pdflatex",
                "pdfLaTeX",
                "pdftex",
                "pdflatex.fmt",
            ),
            (
                Engine::XeLaTeX,
                "xelatex",
                "XeLaTeX",
                "xetex",
                "xelatex.fmt",
            ),
            (
                Engine::LuaLaTeX,
                "lualatex",
                "LuaLaTeX",
                "luahbtex",
                "lualatex.fmt",
            ),
        ] {
            assert_eq!(engine.program(), program);
            assert_eq!(engine.label(), label);
            assert_eq!(engine.format_engine(), format_engine);
            assert_eq!(engine.format_file(), format_file);
            assert_eq!(Engine::from_program(program), Some(engine));
        }
        assert_eq!(Engine::from_program("latex"), None);
    }

    #[test]
    fn detects_miktex_and_texlive_from_engine_version_banners() {
        for banner in [
            "MiKTeX-pdfTeX 4.27 (MiKTeX 26.5)",
            "MiKTeX-XeTeX 4.18 (MiKTeX 26.5)",
            "This is LuaHBTeX, Version 1.25.7 (MiKTeX 26.5)",
        ] {
            assert_eq!(Distribution::detect(banner), Some(Distribution::MiKTeX));
        }
        for banner in [
            "pdfTeX 3.141592653-2.6-1.40.26 (TeX Live 2024)",
            "XeTeX 3.141592653-2.6-0.999996 (TeX Live 2025/Debian)",
            "This is LuaHBTeX, Version 1.18.0 (TeX Live 2024)",
        ] {
            assert_eq!(Distribution::detect(banner), Some(Distribution::TeXLive));
        }
        assert_eq!(Distribution::detect("Custom TeX 1.0"), None);
        assert_eq!(Distribution::MiKTeX.label(), "MiKTeX");
        assert_eq!(Distribution::TeXLive.label(), "TeX Live");
    }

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
    fn uses_distribution_specific_restrictions_and_env() {
        let miktex = latexmk_options(Distribution::MiKTeX, Engine::PdfLaTeX);
        assert!(miktex.contains(&"-latexoption=-disable-installer"));
        assert!(miktex.contains(&"-latexoption=-disable-write18"));
        assert!(latexmk_env(Distribution::MiKTeX).is_empty());

        let texlive = latexmk_options(Distribution::TeXLive, Engine::PdfLaTeX);
        assert!(texlive.contains(&"-no-shell-escape"));
        assert!(texlive.contains(&"-file-line-error"));
        assert!(texlive.contains(&"-latexoption=-no-parse-first-line"));
        assert!(!texlive.iter().any(|arg| arg.contains("disable-installer")));
        assert_eq!(
            latexmk_env(Distribution::TeXLive),
            &[("max_print_line", "4096")]
        );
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
