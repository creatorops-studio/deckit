//! Deck spec: the small JSON DSL an AI agent writes instead of a
//! python-pptx script. One file, one command, one valid .pptx.
//!
//! Coordinates are in inches, origin at the slide's top-left corner.
//! Slide size is 13.333 x 7.5 in (16:9) by default, or 10 x 7.5 in (4:3).
//! Colors are #RRGGBB hex. Fonts name a font family; PowerPoint /
//! LibreOffice resolve it at render time (default Calibri).

use serde::{Deserialize, Serialize};

pub const SLIDE_W_16X9_IN: f64 = 13.333;
pub const SLIDE_H_16X9_IN: f64 = 7.5;
pub const SLIDE_W_4X3_IN: f64 = 10.0;
pub const SLIDE_H_4X3_IN: f64 = 7.5;
/// Maximum slides per deck (a sanity cap against runaway specs).
pub const MAX_SLIDES: usize = 200;
/// Maximum total characters across a deck spec.
pub const MAX_SPEC_CHARS: usize = 2_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Deck {
    pub title: String,
    pub size: String,
    pub theme: Theme,
    pub slides: Vec<Slide>,
}

impl Default for Deck {
    fn default() -> Self {
        Deck {
            title: String::new(),
            size: "16x9".to_string(),
            theme: Theme::default(),
            slides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub bg: String,
    pub fg: String,
    pub accent: String,
    pub font: String,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            bg: "#0F172A".to_string(),
            fg: "#FFFFFF".to_string(),
            accent: "#38BDF8".to_string(),
            font: "Calibri".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "layout", rename_all = "lowercase")]
pub enum Slide {
    /// Big centred title + subtitle.
    Title { title: String, subtitle: Option<String> },
    /// Title + bullet list.
    Bullets { title: String, bullets: Vec<String> },
    /// Title + free paragraph text.
    Text { title: String, body: String },
    /// Title + table. First row is the header row.
    Table { title: String, rows: Vec<Vec<String>> },
    /// Title + bar chart.
    Chart { title: String, chart: ChartSpec },
    /// Free-form shapes on a blank slide.
    Blank { shapes: Vec<Shape> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartSpec {
    #[serde(rename = "type", default = "default_chart_type")]
    pub chart_type: String,
    pub labels: Vec<String>,
    pub series: Vec<ChartSeries>,
}

fn default_chart_type() -> String {
    "bar".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Shape {
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: String,
    },
    Ellipse {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: String,
    },
    Text {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        text: String,
        #[serde(default = "default_text_size")]
        size: f32,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default = "default_align")]
        align: String,
    },
}

fn default_text_size() -> f32 {
    18.0
}

fn default_align() -> String {
    "l".to_string()
}

impl Deck {
    pub fn slide_width_in(&self) -> f64 {
        if self.size == "4x3" {
            SLIDE_W_4X3_IN
        } else {
            SLIDE_W_16X9_IN
        }
    }

    pub fn slide_height_in(&self) -> f64 {
        if self.size == "4x3" {
            SLIDE_H_4X3_IN
        } else {
            SLIDE_H_16X9_IN
        }
    }

    pub fn slide_title<'a>(&self, slide: &'a Slide) -> Option<&'a str> {
        match slide {
            Slide::Title { title, .. } => Some(title),
            Slide::Bullets { title, .. } => Some(title),
            Slide::Text { title, .. } => Some(title),
            Slide::Table { title, .. } => Some(title),
            Slide::Chart { title, .. } => Some(title),
            Slide::Blank { .. } => None,
        }
    }
}

/// Parse a deck spec from JSON text. Caps the input size first so a
/// hostile multi-GB spec cannot OOM the process before parsing.
pub fn parse_deck(text: &str) -> Result<Deck, String> {
    if text.chars().count() > MAX_SPEC_CHARS {
        return Err(format!(
            "deck spec is too large (>{MAX_SPEC_CHARS} characters)"
        ));
    }
    serde_json::from_str(text).map_err(|e| format!("invalid deck JSON: {e}"))
}

/// Keep the caller's JSON spec intact even via a hard link or a Windows case alias.
pub fn check_destination(source: &std::path::Path, output: &std::path::Path) -> Result<(), String> {
    if source == output || same_file::is_same_file(source, output).unwrap_or(false) {
        return Err("choose an output distinct from the input deck".into());
    }
    Ok(())
}

pub fn load_deck(path: &std::path::Path) -> Result<Deck, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse_deck(&text)
}

pub fn parse_hex_color(s: &str) -> Result<(u8, u8, u8), String> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("bad color '{s}' — use #RRGGBB"));
    }
    let v = u32::from_str_radix(h, 16).map_err(|_| format!("bad color '{s}'"))?;
    Ok((((v >> 16) & 0xff) as u8, ((v >> 8) & 0xff) as u8, (v & 0xff) as u8))
}

/// Table header text has no explicit color field. Pick the stronger
/// black/white contrast over the theme accent, in both renderers.
pub(crate) fn header_ink(accent: &str) -> &'static str {
    let Ok((r, g, b)) = parse_hex_color(accent) else {
        return "#FFFFFF"; // invalid input is rejected by deck validation
    };
    let linear = |channel: u8| {
        let v = f64::from(channel) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
    if (l + 0.05) / 0.05 >= 1.05 / (l + 0.05) {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

#[test]
fn header_ink_respects_theme_luminance() {
    assert_eq!(header_ink("#38BDF8"), "#000000");
    assert_eq!(header_ink("#0f172a"), "#FFFFFF");
    assert_eq!(header_ink("#757575"), "#FFFFFF");
    assert_eq!(header_ink("#767676"), "#000000");
}

pub fn hex_color(s: &str) -> String {
    s.strip_prefix('#').unwrap_or(s).to_ascii_uppercase()
}

/// Built-in templates, printed by `deckit template <name>`.
pub fn template(name: &str) -> Option<String> {
    match name {
        "pitch" => Some(
            serde_json::to_string_pretty(&serde_json::json!({
                "title": "Q3 Update",
                "size": "16x9",
                "theme": {"bg": "#0F172A", "fg": "#FFFFFF", "accent": "#38BDF8", "font": "Calibri"},
                "slides": [
                    {"layout": "title", "title": "Q3 Update", "subtitle": "CreatorOps Studio — quarterly review"},
                    {"layout": "bullets", "title": "Highlights", "bullets": ["Revenue up 12% quarter over quarter", "Three free tools shipped to GitHub", "Website live with 33 indexed pages"]},
                    {"layout": "chart", "title": "Monthly signups", "chart": {"type": "bar", "labels": ["Jun", "Jul", "Aug", "Sep"], "series": [{"name": "Signups", "values": [120, 240, 310, 460]}]}},
                    {"layout": "table", "title": "Plan vs actual", "rows": [["Metric", "Plan", "Actual"], ["Signups", "300", "460"], ["Churn", "5%", "3%"]]},
                    {"layout": "text", "title": "Next steps", "body": "Ship the next four free tools, then start Pro. Keep everything offline, MIT, and measured."}
                ]
            }))
            .unwrap(),
        ),
        "title" => Some(
            serde_json::to_string_pretty(&serde_json::json!({
                "title": "My Talk",
                "size": "16x9",
                "theme": {"bg": "#FFFFFF", "fg": "#0F172A", "accent": "#2563EB", "font": "Calibri"},
                "slides": [
                    {"layout": "title", "title": "My Talk", "subtitle": "A subtitle that says what this is about"}
                ]
            }))
            .unwrap(),
        ),
        "bullets" => Some(
            serde_json::to_string_pretty(&serde_json::json!({
                "title": "Status Update",
                "size": "16x9",
                "theme": {"bg": "#FFFFFF", "fg": "#0F172A", "accent": "#2563EB", "font": "Calibri"},
                "slides": [
                    {"layout": "bullets", "title": "This week", "bullets": ["Done: first point", "Doing: second point", "Blocked: third point"]}
                ]
            }))
            .unwrap(),
        ),
        "chart" => Some(
            serde_json::to_string_pretty(&serde_json::json!({
                "title": "Numbers",
                "size": "16x9",
                "theme": {"bg": "#FFFFFF", "fg": "#0F172A", "accent": "#2563EB", "font": "Calibri"},
                "slides": [
                    {"layout": "chart", "title": "Growth", "chart": {"type": "bar", "labels": ["Q1", "Q2", "Q3"], "series": [{"name": "Users", "values": [100, 180, 260]}, {"name": "Paying", "values": [5, 12, 21]}]}}
                ]
            }))
            .unwrap(),
        ),
        "blank" => Some(
            serde_json::to_string_pretty(&serde_json::json!({
                "title": "Custom",
                "size": "16x9",
                "theme": {"bg": "#FFFFFF", "fg": "#0F172A", "accent": "#2563EB", "font": "Calibri"},
                "slides": [
                    {"layout": "blank", "shapes": [
                        {"kind": "rect", "x": 0.5, "y": 0.5, "w": 4.0, "h": 2.0, "fill": "#2563EB"},
                        {"kind": "text", "x": 0.7, "y": 0.9, "w": 3.6, "h": 1.2, "text": "Hello", "size": 32, "bold": true, "color": "#FFFFFF"},
                        {"kind": "ellipse", "x": 9.0, "y": 1.0, "w": 2.0, "h": 2.0, "fill": "#F59E0B"}
                    ]}
                ]
            }))
            .unwrap(),
        ),
        _ => None,
    }
}

pub fn template_names() -> Vec<&'static str> {
    vec!["pitch", "title", "bullets", "chart", "blank"]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pitch_template() {
        let text = template("pitch").unwrap();
        let deck = parse_deck(&text).unwrap();
        assert_eq!(deck.slides.len(), 5);
        assert_eq!(deck.slide_width_in(), SLIDE_W_16X9_IN);
    }

    #[test]
    fn rejects_bad_color() {
        assert!(parse_hex_color("#38BDF8").is_ok());
        assert!(parse_hex_color("not-a-color").is_err());
        assert!(parse_hex_color("#12345").is_err());
    }

    #[test]
    fn rejects_oversized_spec() {
        let big = " ".repeat(MAX_SPEC_CHARS + 1);
        assert!(parse_deck(&big).is_err());
    }
}
