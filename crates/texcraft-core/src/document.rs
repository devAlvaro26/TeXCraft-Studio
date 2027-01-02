use std::fmt;

const BOM: &str = "\u{feff}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentError {
    InvalidUtf8,
    NullByte,
    BareCarriageReturn,
    MixedLineEndings,
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidUtf8 => "The document is not valid UTF-8.",
            Self::NullByte => "The document contains a null byte and may use a different encoding.",
            Self::BareCarriageReturn => {
                "The document contains a carriage return without a line feed."
            }
            Self::MixedLineEndings => "The document mixes LF and CRLF line endings.",
        })
    }
}

impl std::error::Error for DocumentError {}

/// One UTF-8 document. The editor sees LF separators and controls the final
/// newline. The original BOM and line ending style are restored on export.
#[derive(Debug, Clone)]
pub struct Document {
    text: String,
    has_bom: bool,
    line_ending: LineEnding,
    revision: u64,
}

impl Document {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DocumentError> {
        let source = str::from_utf8(bytes).map_err(|_| DocumentError::InvalidUtf8)?;
        let body = source.strip_prefix(BOM);
        let (text, line_ending) = normalize(body.unwrap_or(source))?;
        Ok(Self {
            text,
            has_bom: body.is_some(),
            line_ending,
            revision: 0,
        })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn has_bom(&self) -> bool {
        self.has_bom
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Local edit counter for this open document, starting at zero.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Replace the editor buffer after validating the entire edit.
    pub fn set_text(&mut self, text: &str) -> Result<(), DocumentError> {
        let (text, _) = normalize(text)?;
        if self.text != text {
            self.text = text;
            self.revision += 1;
        }
        Ok(())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut output = String::with_capacity(self.text.len() + BOM.len());
        if self.has_bom {
            output.push_str(BOM);
        }
        match self.line_ending {
            LineEnding::Lf => output.push_str(&self.text),
            LineEnding::Crlf => {
                for (i, line) in self.text.split('\n').enumerate() {
                    if i != 0 {
                        output.push_str("\r\n");
                    }
                    output.push_str(line);
                }
            }
        }
        output.into_bytes()
    }
}

fn normalize(source: &str) -> Result<(String, LineEnding), DocumentError> {
    if source.contains('\0') {
        return Err(DocumentError::NullByte);
    }
    // A single line has no observable style. Use LF for any new lines.
    if !source.contains('\r') {
        return Ok((source.to_owned(), LineEnding::Lf));
    }
    let mut crlf = 0;
    for (index, _) in source.match_indices('\r') {
        if source.as_bytes().get(index + 1) != Some(&b'\n') {
            return Err(DocumentError::BareCarriageReturn);
        }
        crlf += 1;
    }
    if crlf != source.matches('\n').count() {
        return Err(DocumentError::MixedLineEndings);
    }
    Ok((source.replace("\r\n", "\n"), LineEnding::Crlf))
}
