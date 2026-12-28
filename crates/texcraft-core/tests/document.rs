use texcraft_core::{Document, DocumentError, LineEnding};

#[test]
fn round_trips_utf8_without_changing_a_single_byte() {
    for bom in ["", "\u{feff}"] {
        for newline in ["\n", "\r\n"] {
            for body in ["", "π 🦀", "\n", "a\n\nb", "a\nb\n", "a\nb\n\n"] {
                let source = format!("{bom}{}", body.replace('\n', newline));
                let document = Document::from_bytes(source.as_bytes()).unwrap();
                assert_eq!(document.text(), body);
                assert_eq!(document.has_bom(), !bom.is_empty());
                assert_eq!(document.to_bytes(), source.as_bytes());
            }
        }
    }
}

#[test]
fn applies_the_original_format_to_edits_and_preserves_intentional_final_newlines() {
    let mut document = Document::from_bytes(b"\xef\xbb\xbfA\r\nB").unwrap();
    assert_eq!(document.line_ending(), LineEnding::Crlf);
    document.set_text("A\nB\nC").unwrap();
    assert_eq!(document.to_bytes(), b"\xef\xbb\xbfA\r\nB\r\nC");
    document.set_text("A\nB\nC\n").unwrap();
    assert_eq!(document.to_bytes(), b"\xef\xbb\xbfA\r\nB\r\nC\r\n");

    let mut single = Document::from_bytes(b"one line").unwrap();
    assert_eq!(single.line_ending(), LineEnding::Lf);
    single.set_text("one\r\ntwo\r\n").unwrap();
    assert_eq!(single.to_bytes(), b"one\ntwo\n");
}

#[test]
fn rejects_unknown_encodings_and_ambiguous_line_endings() {
    for (bytes, error) in [
        (&b"\xff\xfeA\x00"[..], DocumentError::InvalidUtf8),
        (b"A\x00B\x00", DocumentError::NullByte),
        (b"a\r\nb\nc", DocumentError::MixedLineEndings),
        (b"a\nb\r\nc", DocumentError::MixedLineEndings),
        (b"\r\r\n", DocumentError::BareCarriageReturn),
        (b"one\r", DocumentError::BareCarriageReturn),
    ] {
        assert_eq!(Document::from_bytes(bytes).unwrap_err(), error);
    }
}

#[test]
fn only_distinct_valid_edits_advance_the_revision() {
    let mut document = Document::from_bytes(b"original\r\n").unwrap();
    assert_eq!(document.revision(), 0);
    document.set_text("edited\n").unwrap();
    document.set_text("edited\r\n").unwrap();
    assert_eq!(
        document.set_text("bad\nedit\r\n"),
        Err(DocumentError::MixedLineEndings)
    );
    assert_eq!(document.set_text("bad\0edit"), Err(DocumentError::NullByte));
    assert_eq!(document.text(), "edited\n");
    assert_eq!(document.revision(), 1);
}
