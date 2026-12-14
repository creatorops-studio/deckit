//! Deck validation: the "PowerPoint repair" gate. Runs before every
//! build (and on its own via `deckit validate`), returns machine-readable
//! issues an agent can act on, and refuses to build on errors —
//! the deck is rolled back to nothing instead of shipping a broken .pptx.

use crate::deck::{parse_hex_color, Deck, Shape, Slide, MAX_SLIDES};
use crate::text_width::text_width_pt;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub severity: Severity,
    pub code: String,
    pub slide: Option<usize>,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub slide_count: usize,
    pub issues: Vec<Issue>,
    pub summary: Summary,
    pub pro_notes: Vec<String>,
}

fn err(code: &str, slide: Option<usize>, message: String, suggestion: &str) -> Issue {
    Issue {
        severity: Severity::Error,
        code: code.to_string(),
        slide,
        message,
        suggestion: suggestion.to_string(),
    }
}

fn warn(code: &str, slide: Option<usize>, message: String, suggestion: &str) -> Issue {
    Issue {
        severity: Severity::Warning,
        code: code.to_string(),
        slide,
        message,
        suggestion: suggestion.to_string(),
    }
}

/// Estimate how many lines `text` needs in a box `box_w_in` inches wide
/// at `font_size` points, and whether it fits in `box_h_in` inches.
/// Widths come from the Helvetica AFM table (sibling approach) — an
/// estimate for Calibri, labelled as such in the message.
fn text_fits(text: &str, font_size: f32, box_w_in: f64, box_h_in: f64) -> Option<(usize, f64)> {
    let box_w_pt = box_w_in * 72.0;
    let box_h_pt = box_h_in * 72.0;
    if !box_w_pt.is_finite() || box_w_pt <= 0.0 || !font_size.is_finite() || font_size <= 0.0 {
        return None; // Report invalid geometry or font size separately.
    }
    let mut lines = 0usize;
    let space = text_width_pt(" ", font_size);
    let width = box_w_pt as f32;
    // The PPTX writer emits one paragraph per explicit newline. Preserve
    // blank lines as well; split_whitespace over the whole input erases both.
    for paragraph in text.split('\n') {
        lines += 1;
        let mut line_w = 0.0f32;
        for word in paragraph.split_whitespace() {
            let w = text_width_pt(word, font_size);
            if line_w > 0.0 && line_w + space + w > width {
                lines += 1;
                line_w = 0.0;
            }
            if w <= width {
                if line_w > 0.0 {
                    line_w += space;
                }
                line_w += w;
            } else {
                // A long identifier or a sentence without spaces can wrap
                // many times. Count approximate glyph widths in one pass.
                for ch in word.chars() {
                    let mut bytes = [0; 4];
                    let glyph = text_width_pt(ch.encode_utf8(&mut bytes), font_size);
                    if line_w > 0.0 && line_w + glyph > width {
                        lines += 1;
                        line_w = 0.0;
                    }
                    line_w += glyph;
                }
            }
        }
    }
    let line_h = font_size as f64 * 1.2;
    let needed = lines as f64 * line_h;
    if needed > box_h_pt {
        Some((lines, needed))
    } else {
        None
    }
}

pub fn validate(deck: &Deck) -> Report {
    let mut issues: Vec<Issue> = Vec::new();

    if deck.slides.is_empty() {
        issues.push(err(
            "empty-deck",
            None,
            "deck has no slides".to_string(),
            "Add at least one slide to \"slides\".",
        ));
    }
    if deck.slides.len() > MAX_SLIDES {
        issues.push(err(
            "too-many-slides",
            None,
            format!("deck has {} slides (max {MAX_SLIDES})", deck.slides.len()),
            "Split the deck into smaller decks.",
        ));
    }
    if deck.size != "16x9" && deck.size != "4x3" {
        issues.push(err(
            "bad-size",
            None,
            format!("unknown size '{}' (use \"16x9\" or \"4x3\")", deck.size),
            "Set \"size\" to \"16x9\" or \"4x3\".",
        ));
    }
    for (label, color) in [
        ("theme.bg", &deck.theme.bg),
        ("theme.fg", &deck.theme.fg),
        ("theme.accent", &deck.theme.accent),
    ] {
        if let Err(e) = parse_hex_color(color) {
            issues.push(err(
                "bad-color",
                None,
                format!("{label}: {e}"),
                "Use #RRGGBB hex colors in the theme.",
            ));
        }
    }
    if deck.theme.font.trim().is_empty() {
        issues.push(err(
            "bad-font",
            None,
            "theme.font is empty".to_string(),
            "Set a font family name, e.g. \"Calibri\".",
        ));
    }

    let w = deck.slide_width_in();
    let h = deck.slide_height_in();

    for (i, slide) in deck.slides.iter().enumerate() {
        let n = i + 1;
        match slide {
            Slide::Title { title, subtitle } => {
                if title.trim().is_empty() {
                    issues.push(err(
                        "empty-title",
                        Some(n),
                        "title slide has an empty title".to_string(),
                        "Give the title slide a non-empty \"title\".",
                    ));
                } else if let Some((lines, needed)) =
                    text_fits(title, 44.0, w - 2.0, 2.2)
                {
                    issues.push(warn(
                        "text-overflow",
                        Some(n),
                        format!("title needs ~{lines} lines (~{needed:.0}pt) but the title box is ~158pt tall (estimate)"),
                        "Shorten the title or split it across two lines.",
                    ));
                }
                if let Some(sub) = subtitle {
                    if let Some((lines, needed)) = text_fits(sub, 20.0, w - 4.0, 1.0) {
                        issues.push(warn(
                            "text-overflow",
                            Some(n),
                            format!("subtitle needs ~{lines} lines (~{needed:.0}pt) but the subtitle box is ~72pt tall (estimate)"),
                            "Shorten the subtitle.",
                        ));
                    }
                }
            }
            Slide::Bullets { title, bullets } => {
                check_title(title, n, &mut issues);
                if bullets.is_empty() {
                    issues.push(err(
                        "empty-bullets",
                        Some(n),
                        "bullets slide has no bullets".to_string(),
                        "Add at least one string to \"bullets\".",
                    ));
                }
                if bullets.len() > 12 {
                    issues.push(warn(
                        "too-many-bullets",
                        Some(n),
                        format!("{} bullets on one slide is a lot to read", bullets.len()),
                        "Split into two slides.",
                    ));
                }
                for b in bullets {
                    if let Some((lines, needed)) = text_fits(b, 20.0, w - 2.5, 0.45) {
                        issues.push(warn(
                            "text-overflow",
                            Some(n),
                            format!("bullet needs ~{lines} lines (~{needed:.0}pt) but a bullet row is ~32pt tall (estimate): \"{}\"", truncate(b, 40)),
                            "Shorten the bullet or split it into two bullets.",
                        ));
                    }
                }
            }
            Slide::Text { title, body } => {
                check_title(title, n, &mut issues);
                if body.trim().is_empty() {
                    issues.push(err(
                        "empty-body",
                        Some(n),
                        "text slide has an empty body".to_string(),
                        "Add a \"body\" string.",
                    ));
                } else if let Some((lines, needed)) = text_fits(body, 18.0, w - 2.0, h - 2.6) {
                    issues.push(warn(
                        "text-overflow",
                        Some(n),
                        format!("body needs ~{lines} lines (~{needed:.0}pt) but the body box is ~{:.0}pt tall (estimate)", (h - 2.6) * 72.0),
                        "Shorten the body or split it into two slides.",
                    ));
                }
            }
            Slide::Table { title, rows } => {
                check_title(title, n, &mut issues);
                if rows.is_empty() {
                    issues.push(err(
                        "empty-table",
                        Some(n),
                        "table slide has no rows".to_string(),
                        "Add at least a header row to \"rows\".",
                    ));
                } else {
                    let cols = rows[0].len();
                    if cols == 0 {
                        issues.push(err(
                            "empty-table",
                            Some(n),
                            "table header row is empty".to_string(),
                            "Give the header row at least one column.",
                        ));
                    }
                    for (ri, row) in rows.iter().enumerate() {
                        if row.len() != cols {
                            issues.push(err(
                                "ragged-table",
                                Some(n),
                                format!("row {} has {} cells but the header has {cols}", ri + 1, row.len()),
                                "Make every row the same length as the header row.",
                            ));
                        }
                    }
                    if rows.len() > 12 {
                        issues.push(warn(
                            "too-many-rows",
                            Some(n),
                            format!("table has {} rows; it will be cramped", rows.len()),
                            "Split the table across two slides.",
                        ));
                    }
                }
            }
            Slide::Chart { title, chart } => {
                check_title(title, n, &mut issues);
                if chart.chart_type != "bar" {
                    issues.push(err(
                        "bad-chart-type",
                        Some(n),
                        format!("unknown chart type '{}' (only \"bar\" in free v1)", chart.chart_type),
                        "Set \"type\" to \"bar\".",
                    ));
                }
                if chart.labels.is_empty() {
                    issues.push(err(
                        "empty-chart",
                        Some(n),
                        "chart has no labels".to_string(),
                        "Add category labels to \"labels\".",
                    ));
                }
                if chart.series.is_empty() {
                    issues.push(err(
                        "empty-chart",
                        Some(n),
                        "chart has no series".to_string(),
                        "Add at least one series with \"name\" and \"values\".",
                    ));
                }
                for s in &chart.series {
                    if s.values.len() != chart.labels.len() {
                        issues.push(err(
                            "chart-length-mismatch",
                            Some(n),
                            format!(
                                "series '{}' has {} values but there are {} labels",
                                s.name,
                                s.values.len(),
                                chart.labels.len()
                            ),
                            "Make every series the same length as \"labels\".",
                        ));
                    }
                    if s.values.iter().any(|v| !v.is_finite()) {
                        issues.push(err(
                            "bad-chart-value",
                            Some(n),
                            format!("series '{}' has a non-finite value (NaN/inf)", s.name),
                            "Use finite numbers in \"values\".",
                        ));
                    }
                }
            }
            Slide::Blank { shapes } => {
                if shapes.is_empty() {
                    issues.push(err(
                        "empty-blank",
                        Some(n),
                        "blank slide has no shapes".to_string(),
                        "Add at least one shape, or use another layout.",
                    ));
                }
                for shape in shapes {
                    match shape {
                        Shape::Rect { x, y, w: sw, h: sh, fill }
                        | Shape::Ellipse { x, y, w: sw, h: sh, fill } => {
                            check_box(*x, *y, *sw, *sh, w, h, n, &mut issues);
                            if let Err(e) = parse_hex_color(fill) {
                                issues.push(err(
                                    "bad-color",
                                    Some(n),
                                    format!("shape fill: {e}"),
                                    "Use #RRGGBB hex colors for shape fills.",
                                ));
                            }
                        }
                        Shape::Text {
                            x,
                            y,
                            w: sw,
                            h: sh,
                            text,
                            size,
                            color,
                            align,
                            ..
                        } => {
                            check_box(*x, *y, *sw, *sh, w, h, n, &mut issues);
                            if !matches!(align.as_str(), "l" | "c" | "r" | "ctr") {
                                issues.push(err(
                                    "bad-align",
                                    Some(n),
                                    format!("text align '{align}' is not one of l/c/r/ctr"),
                                    "Set \"align\" to \"l\", \"c\", \"r\" or \"ctr\".",
                                ));
                            }
                            if *size <= 0.0 || *size > 200.0 {
                                issues.push(err(
                                    "bad-font-size",
                                    Some(n),
                                    format!("font size {size} is out of range (0–200pt)"),
                                    "Set \"size\" between 6 and 200.",
                                ));
                            }
                            if let Some(c) = color {
                                if let Err(e) = parse_hex_color(c) {
                                    issues.push(err(
                                        "bad-color",
                                        Some(n),
                                        format!("text color: {e}"),
                                        "Use #RRGGBB hex colors for text.",
                                    ));
                                }
                            }
                            if let Some((lines, needed)) = text_fits(text, *size, *sw, *sh) {
                                issues.push(warn(
                                    "text-overflow",
                                    Some(n),
                                    format!("text needs ~{lines} lines (~{needed:.0}pt) but the box is ~{:.0}pt tall (estimate): \"{}\"", sh * 72.0, truncate(text, 40)),
                                    "Enlarge the box or shrink the text.",
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    let errors = issues
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning)
        .count();
    let info = issues
        .iter()
        .filter(|i| i.severity == Severity::Info)
        .count();

    Report {
        slide_count: deck.slides.len(),
        issues,
        summary: Summary {
            errors,
            warnings,
            info,
        },
        pro_notes: vec![
            "Pro (coming later, $10-29/month) adds template packs, brand kits, batch builds and a Cloud API. Free stays free and offline.".to_string(),
        ],
    }
}

fn check_title(title: &str, n: usize, issues: &mut Vec<Issue>) {
    if title.trim().is_empty() {
        issues.push(err(
            "empty-title",
            Some(n),
            "slide has an empty title".to_string(),
            "Give the slide a non-empty \"title\".",
        ));
    }
}

fn check_box(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    slide_w: f64,
    slide_h: f64,
    n: usize,
    issues: &mut Vec<Issue>,
) {
    if !(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite()) {
        issues.push(err(
            "bad-geometry",
            Some(n),
            "shape has a non-finite coordinate".to_string(),
            "Use finite numbers for x, y, w, h.",
        ));
        return;
    }
    if w <= 0.0 || h <= 0.0 {
        issues.push(err(
            "bad-geometry",
            Some(n),
            format!("shape is {w:.2} x {h:.2} in — width and height must be positive"),
            "Give the shape a positive width and height.",
        ));
    }
    if x < 0.0 || y < 0.0 || x + w > slide_w + 0.001 || y + h > slide_h + 0.001 {
        issues.push(warn(
            "shape-off-slide",
            Some(n),
            format!("shape at ({x:.2}, {y:.2}) size {w:.2} x {h:.2} in extends past the {slide_w:.2} x {slide_h:.2} in slide"),
            "Move the shape inside the slide or shrink it.",
        ));
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max).collect::<String>())
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::parse_deck;

    fn pitch() -> Deck {
        parse_deck(&crate::deck::template("pitch").unwrap()).unwrap()
    }

    #[test]
    fn pitch_template_is_clean() {
        let r = validate(&pitch());
        assert_eq!(r.summary.errors, 0, "{:?}", r.issues);
    }

    #[test]
    fn ragged_table_is_an_error() {
        let mut d = pitch();
        d.slides.push(Slide::Table {
            title: "Bad".into(),
            rows: vec![vec!["a".into(), "b".into()], vec!["only-one".into()]],
        });
        let r = validate(&d);
        assert!(r.issues.iter().any(|i| i.code == "ragged-table"));
        assert!(r.summary.errors >= 1);
    }

    #[test]
    fn chart_length_mismatch_is_an_error() {
        let mut d = pitch();
        d.slides.push(Slide::Chart {
            title: "Bad".into(),
            chart: crate::deck::ChartSpec {
                chart_type: "bar".into(),
                labels: vec!["a".into(), "b".into()],
                series: vec![crate::deck::ChartSeries {
                    name: "x".into(),
                    values: vec![1.0],
                }],
            },
        });
        let r = validate(&d);
        assert!(r.issues.iter().any(|i| i.code == "chart-length-mismatch"));
    }

    #[test]
    fn shape_off_slide_warns() {
        let mut d = pitch();
        d.slides.push(Slide::Blank {
            shapes: vec![Shape::Rect {
                x: 12.0,
                y: 0.5,
                w: 3.0,
                h: 1.0,
                fill: "#FF0000".into(),
            }],
        });
        let r = validate(&d);
        assert!(r.issues.iter().any(|i| i.code == "shape-off-slide"));
    }

    #[test]
    fn bad_align_is_an_error() {
        let mut d = pitch();
        d.slides.push(Slide::Blank {
            shapes: vec![Shape::Text {
                x: 0.5,
                y: 0.5,
                w: 4.0,
                h: 1.0,
                text: "hi".into(),
                size: 18.0,
                bold: false,
                color: None,
                align: "l\"><a:t>INJECTED</a:t>".into(),
            }],
        });
        let r = validate(&d);
        assert!(r.issues.iter().any(|i| i.code == "bad-align"));
        assert!(r.summary.errors >= 1);
    }
}
