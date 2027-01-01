use std::path::PathBuf;

/// A point in unrotated PDF points from the top left of a one-based page.
#[derive(Debug, PartialEq)]
pub struct PdfPoint {
    pub page: u32,
    pub x: f64,
    pub y: f64,
}

impl PdfPoint {
    pub fn new(page: u32, x: f64, y: f64) -> Option<Self> {
        (page > 0
            && [x, y]
                .into_iter()
                .all(|n| n.is_finite() && (0.0..=1_000_000.0).contains(&n)))
        .then_some(Self { page, x, y })
    }
}

// Read one complete result at a time. Never combine fields from adjacent hits.
fn hits(response: &str) -> Option<impl Iterator<Item = &str>> {
    let (_, body) = response.split_once("SyncTeX result begin")?;
    let (body, _) = body.split_once("SyncTeX result end")?;
    Some(body.split("\nOutput:").skip(1))
}

fn field<'a>(hit: &'a str, key: &str) -> Option<&'a str> {
    hit.lines().skip(1).find_map(|line| line.strip_prefix(key))
}

/// Return the first usable result from the command-line utility's view query.
pub fn synctex_view(response: &str) -> Option<PdfPoint> {
    hits(response)?.find_map(|hit| {
        PdfPoint::new(
            field(hit, "Page:")?.parse().ok()?,
            field(hit, "x:")?.parse().ok()?,
            field(hit, "y:")?.parse().ok()?,
        )
    })
}

/// The reported path is untrusted until matched against the workspace catalog.
/// An unknown column is common and still allows navigation to the source line.
pub fn synctex_edit(response: &str) -> Option<(PathBuf, u32)> {
    hits(response)?.find_map(|hit| {
        let path = field(hit, "Input:")?;
        let line = field(hit, "Line:")?.parse().ok()?;
        (!path.is_empty() && line > 0).then(|| (PathBuf::from(path), line))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_fields_are_bounded_and_belong_to_one_hit() {
        let response = |body: &str| {
            format!("SyncTeX result begin\r\nOutput:test.pdf\r\n{body}\r\nSyncTeX result end")
        };
        for bad in [
            "Page:0\nx:1\ny:1",
            "Page:2\nx:NaN\ny:3",
            "Page:3\nx:4\nOutput:a.pdf\ny:5",
        ] {
            assert!(synctex_view(&response(bad)).is_none());
        }
        assert_eq!(
            synctex_view(&response("Page:2\nx:0.25\ny:23.5")),
            PdfPoint::new(2, 0.25, 23.5)
        );
        assert!(synctex_edit(&response("Input:x.tex\nLine:0")).is_none());
        let hit = response("Input:C:/Thesis α/chapter.tex\r\nLine:4\r\nColumn:-1");
        assert_eq!(
            synctex_edit(&hit),
            Some((PathBuf::from("C:/Thesis α/chapter.tex"), 4))
        );
    }
}
