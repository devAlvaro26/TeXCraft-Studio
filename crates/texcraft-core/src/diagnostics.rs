use std::borrow::Cow;
use std::num::NonZeroU32;

/// A location reported by TeX. The path is untrusted log text until resolved
/// against the open project by the host. Line numbers are one-based.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiagnostic {
    pub file: String,
    pub line: NonZeroU32,
    pub message: String,
}

/// Read a citation key from a single final-pass engine warning. The engine
/// omits the filename, so its input line alone is not a navigation target.
pub fn undefined_citation(line: &str) -> Option<&str> {
    let warning = line.trim_start().strip_prefix("LaTeX Warning: Citation ")?;
    let quoted = warning.strip_prefix(['`', '\''])?;
    let (key, context) = quoted.split_once("' on page ")?;
    if key.is_empty() || key.chars().any(char::is_control) || !context.contains(" undefined") {
        return None;
    }
    Some(key)
}

/// Read the input summary from a MakeIndex transcript. MakeIndex can
/// produce an index and exit successfully despite rejecting some entries.
pub fn rejected_index_entries(transcript: &str) -> u32 {
    transcript
        .lines()
        .rev()
        .find_map(|line| {
            let summary = line.trim_end().strip_suffix(" rejected).")?;
            let (prefix, count) = summary.rsplit_once(" accepted, ")?;
            let (_, accepted) = prefix.rsplit_once("done (")?;
            accepted
                .strip_suffix(" entries")
                .or_else(|| accepted.strip_suffix(" entry"))?
                .parse::<u32>()
                .ok()?;
            count.parse().ok()
        })
        .unwrap_or(0)
}

/// Extracts `file:line: message` records. Keep the raw log for unlocated
/// warnings, nonstandard wrapping and the context following an error.
pub fn file_diagnostics(log: &str) -> Vec<FileDiagnostic> {
    let mut diagnostics = Vec::new();
    let mut lines = log.lines().peekable();
    while let Some(mut line) = lines.next() {
        // MiKTeX's pdfTeX and LuaTeX wrap at 79 and 80 bytes respectively.
        // Bound reconstruction and keep adjacent diagnostics independent.
        let width = line.len();
        let starts_path = line.starts_with("./")
            || line.starts_with('/')
            || line.get(1..3).is_some_and(|s| matches!(s, ":/" | ":\\"));
        let mut record = Cow::Borrowed(line);
        while starts_path && matches!(width, 79 | 80) && line.len() == width && record.len() < 4096
        {
            let Some(&next) = lines.peek() else { break };
            if parse_file_diagnostic(&record).is_some() && parse_file_diagnostic(next).is_some() {
                break;
            }
            record.to_mut().push_str(next);
            line = next;
            lines.next();
        }
        if let Some(diagnostic) = parse_file_diagnostic(&record) {
            diagnostics.push(diagnostic);
        }
    }
    diagnostics
}

fn parse_file_diagnostic(record: &str) -> Option<FileDiagnostic> {
    let record = record.trim();
    // A drive letter may precede the path, and the message may contain colons.
    for (index, _) in record.match_indices(':') {
        let file = &record[..index];
        let (number, message) = record[index + 1..].split_once(':')?;
        if file.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let message = message.trim();
        if message.is_empty() {
            return None;
        }
        return Some(FileDiagnostic {
            file: file.to_owned(),
            line: number.parse().ok()?,
            message: message.to_owned(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_makeindex_scan_totals_without_counting_output_warnings() {
        let log = "!! Input index error (file = main.idx, line = 2):\r\ndone (1 entry accepted, 2 rejected).\r\nGenerating output file main.ind....done (5 lines written, 1 warning).";
        assert_eq!(rejected_index_entries(log), 2);
        assert_eq!(
            rejected_index_entries(
                "Scanning input file main.idx....done (3 entries accepted, 0 rejected)."
            ),
            0
        );
        assert_eq!(
            rejected_index_entries("done (2 entries accepted, 1 rejected)."),
            1
        );
        for incomplete in [
            "",
            "done (2 entries accepted, 3",
            "7 rejected).",
            "done (1 entry accepted, 4294967296 rejected).",
        ] {
            assert_eq!(rejected_index_entries(incomplete), 0);
        }
    }

    #[test]
    fn reads_classic_and_biblatex_keys_without_guessing_a_source_path() {
        for quote in ['`', '\''] {
            let line = format!(
                "LaTeX Warning: Citation {quote}müller:2024' on page 2 undefined on input line 8."
            );
            assert_eq!(undefined_citation(&line), Some("müller:2024"));
        }
        for line in [
            "LaTeX Warning: Reference `label' on page 1 undefined on input line 3.",
            "LaTeX Warning: Citation '' on page 1 undefined on input line 4.",
            "LaTeX Warning: Citation 'key' on page 2",
            "LaTeX Warning: There were undefined references.",
            "  Citation 'key' on page 2 undefined on input line 4",
        ] {
            assert_eq!(undefined_citation(line), None);
        }
    }

    #[test]
    fn rebuilds_paths_wrapped_at_both_observed_widths() {
        for width in [79, 80] {
            let first = format!("C:/{}", "a".repeat(width - 3));
            let second = "b".repeat(width);
            let log = format!("noise\r\n{first}\r\n{second}\r\n/chapter.tex:2: Missing $.\r\n");
            let diagnostics = file_diagnostics(&log);
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(diagnostics[0].file, format!("{first}{second}/chapter.tex"));
            assert_eq!(diagnostics[0].line.get(), 2);
        }
    }

    #[test]
    fn keeps_adjacent_diagnostics_separate_at_a_wrap_boundary() {
        let first = format!("./main.tex:1: {}", "x".repeat(66));
        assert_eq!(first.len(), 80);
        let diagnostics = file_diagnostics(&format!("{first}\n./other.tex:3: Error"));
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[1].file, "./other.tex");
    }

    #[test]
    fn preserves_drive_letters_unicode_and_message_context() {
        let record = "C:\\My thesis\\résumé.tex:23: LaTeX Error: Missing $ inserted.\r\n";
        let diagnostic = parse_file_diagnostic(record).unwrap();
        assert_eq!(diagnostic.file, r"C:\My thesis\résumé.tex");
        assert_eq!(diagnostic.line.get(), 23);
        assert_eq!(diagnostic.message, "LaTeX Error: Missing $ inserted.");
    }

    #[test]
    fn recognizes_a_relative_path_in_an_included_source() {
        let diagnostic =
            parse_file_diagnostic("./parts/a.tex:1: Undefined control sequence.").unwrap();
        assert_eq!(diagnostic.file, "./parts/a.tex");
        assert_eq!(diagnostic.line.get(), 1);
    }

    #[test]
    fn ignores_unlocated_or_incomplete_records() {
        for record in [
            "! Undefined control sequence.",
            "LaTeX Warning: Label(s) may have changed.",
            "main.tex:0: Invalid line",
            "main.tex:4294967296: Out of range",
            "main.tex:?: Unknown line",
            "main.tex:2: ",
            ":1: No file",
        ] {
            assert_eq!(parse_file_diagnostic(record), None, "{record}");
        }
    }
}
