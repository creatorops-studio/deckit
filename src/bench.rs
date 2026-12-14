//! Benchmarks, measured on this machine — never copied from marketing.
//!
//! - Timing: `Instant` around building the sample deck (3 runs).
//! - Memory: peak RSS (VmHWM) from /proc/self/status (Linux).
//! - Binary size: size of the running executable.
//! - Token estimate: `tokens ≈ characters / 4` (standard approximation,
//!   stated in the output). The comparison script is the canonical
//!   python-pptx script an agent would write for the same deck; the deck
//!   spec JSON is what this CLI takes instead.

use crate::deck::load_deck;
use crate::pptx;
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Serialize)]
pub struct Benchmark {
    pub file: String,
    pub slide_count: usize,
    pub build_ms: Vec<f64>,
    pub binary_bytes: u64,
    pub peak_rss_kb: u64,
    pub token_estimate: TokenEstimate,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenEstimate {
    pub method: String,
    pub deck_spec_chars: usize,
    pub deck_spec_tokens: usize,
    pub python_pptx_script_chars: usize,
    pub python_pptx_script_tokens: usize,
    pub savings_ratio: f64,
}

/// The canonical python-pptx script an agent would write to build the
/// same 5-slide pitch deck (title, bullets, chart, table, text).
/// Kept verbatim so the token comparison is reproducible.
pub const CANONICAL_PYTHON_PPTX_SCRIPT: &str = r#"from pptx import Presentation
from pptx.util import Inches, Pt
from pptx.enum.text import PP_ALIGN
from pptx.chart.data import ChartData
from pptx.enum.chart import XL_CHART_TYPE
from pptx.dml.color import RGBColor

prs = Presentation()
prs.slide_width = Inches(13.333)
prs.slide_height = Inches(7.5)
BG = RGBColor(0x0F, 0x17, 0x2A)
FG = RGBColor(0xFF, 0xFF, 0xFF)
ACCENT = RGBColor(0x38, 0xBD, 0xF8)
blank = prs.slide_layouts[6]

def add_text(slide, left, top, width, height, text, size=18, bold=False, color=FG, align=PP_ALIGN.LEFT):
    tx = slide.shapes.add_textbox(Inches(left), Inches(top), Inches(width), Inches(height))
    tf = tx.text_frame
    tf.word_wrap = True
    p = tf.paragraphs[0]
    p.text = text
    p.font.size = Pt(size)
    p.font.bold = bold
    p.font.color.rgb = color
    p.alignment = align
    return tx

def add_rect(slide, left, top, width, height, color):
    shape = slide.shapes.add_shape(1, Inches(left), Inches(top), Inches(width), Inches(height))
    shape.fill.solid()
    shape.fill.fore_color.rgb = color
    shape.line.fill.background()
    return shape

# Slide 1: title
s = prs.slides.add_slide(blank)
add_rect(s, 5.67, 2.25, 2.0, 0.08, ACCENT)
add_text(s, 1.0, 2.55, 11.33, 1.7, "Q3 Update", size=44, bold=True, align=PP_ALIGN.CENTER)
add_text(s, 1.5, 4.45, 10.33, 0.9, "CreatorOps Studio — quarterly review", size=20, align=PP_ALIGN.CENTER)

# Slide 2: bullets
s = prs.slides.add_slide(blank)
add_rect(s, 0, 0, 13.333, 0.12, ACCENT)
add_text(s, 0.6, 0.45, 12.13, 0.95, "Highlights", size=32, bold=True)
bullets = ["Revenue up 12% quarter over quarter",
           "Three free tools shipped to GitHub",
           "Website live with 33 indexed pages"]
tx = s.shapes.add_textbox(Inches(0.8), Inches(1.7), Inches(11.73), Inches(5.3))
tf = tx.text_frame
tf.word_wrap = True
for i, b in enumerate(bullets):
    p = tf.paragraphs[0] if i == 0 else tf.add_paragraph()
    p.text = f"•  {b}"
    p.font.size = Pt(20)
    p.space_before = Pt(10)

# Slide 3: chart
s = prs.slides.add_slide(blank)
add_rect(s, 0, 0, 13.333, 0.12, ACCENT)
add_text(s, 0.6, 0.45, 12.13, 0.95, "Monthly signups", size=32, bold=True)
data = ChartData()
data.categories = ["Jun", "Jul", "Aug", "Sep"]
data.add_series("Signups", (120, 240, 310, 460))
s.shapes.add_chart(XL_CHART_TYPE.COLUMN_CLUSTERED,
                   Inches(0.8), Inches(1.7), Inches(11.73), Inches(5.3), data)

# Slide 4: table
s = prs.slides.add_slide(blank)
add_rect(s, 0, 0, 13.333, 0.12, ACCENT)
add_text(s, 0.6, 0.45, 12.13, 0.95, "Plan vs actual", size=32, bold=True)
rows = [["Metric", "Plan", "Actual"],
        ["Signups", "300", "460"],
        ["Churn", "5%", "3%"]]
tbl_shape = s.shapes.add_table(len(rows), len(rows[0]),
                               Inches(0.8), Inches(1.7), Inches(11.73), Inches(5.3))
tbl = tbl_shape.table
for ri, row in enumerate(rows):
    for ci, val in enumerate(row):
        cell = tbl.cell(ri, ci)
        cell.text = val
        for p in cell.text_frame.paragraphs:
            for r in p.runs:
                r.font.size = Pt(14)
                r.font.bold = ri == 0

# Slide 5: text
s = prs.slides.add_slide(blank)
add_rect(s, 0, 0, 13.333, 0.12, ACCENT)
add_text(s, 0.6, 0.45, 12.13, 0.95, "Next steps", size=32, bold=True)
add_text(s, 0.8, 1.7, 11.73, 5.3,
         "Ship the next four free tools, then start Pro. "
         "Keep everything offline, MIT, and measured.", size=18)

prs.save("deck.pptx")
"#;

fn approx_tokens(chars: usize) -> usize {
    chars.div_ceil(4)
}

#[cfg(not(windows))]
fn peak_rss_kb() -> u64 {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return 0;
    };
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
        }
    }
    0
}

pub fn run(path: &Path) -> Result<Benchmark, String> {
    let deck = load_deck(path)?;
    let mut build_ms = Vec::new();
    for _ in 0..3 {
        let t0 = Instant::now();
        let _ = pptx::build_pptx(&deck)?;
        build_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let binary_bytes = std::env::current_exe()
        .and_then(std::fs::metadata)
        .map(|m| m.len())
        .unwrap_or(0);

    let spec = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let spec_chars = spec.chars().count();
    let script_chars = CANONICAL_PYTHON_PPTX_SCRIPT.chars().count();
    let spec_tokens = approx_tokens(spec_chars);
    let script_tokens = approx_tokens(script_chars);
    let ratio = script_tokens as f64 / spec_tokens.max(1) as f64;

    Ok(Benchmark {
        file: path.display().to_string(),
        slide_count: deck.slides.len(),
        build_ms,
        binary_bytes,
        peak_rss_kb: peak_rss_kb(),
        token_estimate: TokenEstimate {
            method: "tokens ~= characters / 4 (standard approximation); script is the canonical python-pptx script an agent would write for the same 5-slide deck".to_string(),
            deck_spec_chars: spec_chars,
            deck_spec_tokens: spec_tokens,
            python_pptx_script_chars: script_chars,
            python_pptx_script_tokens: script_tokens,
            savings_ratio: (ratio * 10.0).round() / 10.0,
        },
    })
}


/// Peak working set of this process in KiB, or zero if unavailable.
#[cfg(windows)]
fn peak_rss_kb() -> u64 {
    use windows_sys::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    counters.cb = size;
    // SAFETY: the current-process pseudo handle does not need closing;
    // the writable buffer and byte count describe exactly the same struct.
    if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) } == 0 {
        return 0;
    }
    (counters.PeakWorkingSetSize / 1024) as u64
}
