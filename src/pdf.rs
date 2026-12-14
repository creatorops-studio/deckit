//! PDF export: render each slide to a PDF page using portable lopdf operations.
//!
//! Honest limitation, stated in the README too: this is a *basic*
//! renderer — background, rectangles, text and tables as text rows, and
//! simple bar charts drawn as rectangles. It is not a pixel-perfect
//! PowerPoint render (no theme engine, no DrawingML chart). It exists so
//! an agent can preview a deck as a PDF without LibreOffice. For a
//! faithful render, open the .pptx in PowerPoint/LibreOffice.

use crate::deck::{Deck, Shape, Slide};
use crate::paper::{self, Canvas};

fn set_color(ops: &mut Canvas, hex: &str) {
    let (r, g, b) = crate::deck::parse_hex_color(hex).unwrap_or((0, 0, 0));
    ops.op("rg", [r, g, b].map(|v| (v as f32 / 255.0).into()).to_vec());
}

fn pt(inches: f64) -> f32 {
    (inches * 72.0) as f32
}

fn fill_rect(ops: &mut Canvas, x: f64, y: f64, w: f64, h: f64, fill: &str, page_h: f64) {
    set_color(ops, fill);
    ops.op(
        "re",
        vec![
            pt(x).into(),
            pt(page_h - y - h).into(),
            pt(w).into(),
            pt(h).into(),
        ],
    );
    ops.op("f", vec![]);
}

fn draw_text(
    ops: &mut Canvas,
    text: &str,
    x: f64,
    y: f64,
    size: f32,
    bold: bool,
    color: &str,
    page_h: f64,
) {
    set_color(ops, color);
    for (i, line) in text.lines().enumerate() {
        ops.text(
            line,
            pt(x),
            pt(page_h - y) - size * (1.0 + 1.2 * i as f32),
            size,
            bold,
        );
    }
}

pub fn export_pdf(deck: &Deck, output: &std::path::Path) -> Result<u64, String> {
    let w_in = deck.slide_width_in();
    let h_in = deck.slide_height_in();
    let mut pages = Vec::new();

    for slide in &deck.slides {
        let mut ops = Canvas::default();
        fill_rect(&mut ops, 0.0, 0.0, w_in, h_in, &deck.theme.bg, h_in);

        match slide {
            Slide::Title { title, subtitle } => {
                fill_rect(
                    &mut ops,
                    w_in / 2.0 - 1.0,
                    2.25,
                    2.0,
                    0.08,
                    &deck.theme.accent,
                    h_in,
                );
                draw_text(&mut ops, title, 1.0, 2.55, 44.0, true, &deck.theme.fg, h_in);
                if let Some(sub) = subtitle {
                    draw_text(&mut ops, sub, 1.5, 4.45, 20.0, false, &deck.theme.fg, h_in);
                }
            }
            Slide::Bullets { title, bullets } => {
                fill_rect(&mut ops, 0.0, 0.0, w_in, 0.12, &deck.theme.accent, h_in);
                draw_text(&mut ops, title, 0.6, 0.45, 32.0, true, &deck.theme.fg, h_in);
                let mut y = 1.7;
                for b in bullets {
                    draw_text(
                        &mut ops,
                        &format!("•  {b}"),
                        0.8,
                        y,
                        20.0,
                        false,
                        &deck.theme.fg,
                        h_in,
                    );
                    y += 0.5;
                }
            }
            Slide::Text { title, body } => {
                fill_rect(&mut ops, 0.0, 0.0, w_in, 0.12, &deck.theme.accent, h_in);
                draw_text(&mut ops, title, 0.6, 0.45, 32.0, true, &deck.theme.fg, h_in);
                let mut y = 1.7;
                for line in body.split('\n') {
                    draw_text(&mut ops, line, 0.8, y, 18.0, false, &deck.theme.fg, h_in);
                    y += 0.45;
                }
            }
            Slide::Table { title, rows } => {
                fill_rect(&mut ops, 0.0, 0.0, w_in, 0.12, &deck.theme.accent, h_in);
                draw_text(&mut ops, title, 0.6, 0.45, 32.0, true, &deck.theme.fg, h_in);
                let mut y = 1.7;
                let cols = rows.first().map(|r| r.len()).unwrap_or(1).max(1) as f64;
                let col_w = (w_in - 1.6) / cols;
                for (ri, row) in rows.iter().enumerate() {
                    if ri == 0 {
                        fill_rect(
                            &mut ops,
                            0.8,
                            y - 0.05,
                            w_in - 1.6,
                            0.45,
                            &deck.theme.accent,
                            h_in,
                        );
                    }
                    for (ci, cell) in row.iter().enumerate() {
                        let color = if ri == 0 {
                            crate::deck::header_ink(&deck.theme.accent)
                        } else {
                            deck.theme.fg.as_str()
                        };
                        draw_text(
                            &mut ops,
                            cell,
                            0.85 + ci as f64 * col_w,
                            y,
                            14.0,
                            ri == 0,
                            color,
                            h_in,
                        );
                    }
                    y += 0.5;
                }
            }
            Slide::Chart { title, chart } => {
                fill_rect(&mut ops, 0.0, 0.0, w_in, 0.12, &deck.theme.accent, h_in);
                draw_text(&mut ops, title, 0.6, 0.45, 32.0, true, &deck.theme.fg, h_in);
                let max = chart
                    .series
                    .iter()
                    .flat_map(|s| s.values.iter().copied())
                    .fold(0.0f64, f64::max)
                    .max(1.0);
                let n = chart.labels.len().max(1) as f64;
                let plot_w = w_in - 2.0;
                let plot_h = 4.0;
                let base_y = 1.7 + plot_h;
                let bar_w = plot_w / n * 0.55;
                for (si, ser) in chart.series.iter().enumerate() {
                    let color = ["#38BDF8", "#F59E0B", "#10B981", "#EF4444", "#8B5CF6"][si % 5];
                    for (li, v) in ser.values.iter().enumerate() {
                        let bh = v / max * plot_h;
                        let x = 1.0
                            + li as f64 * (plot_w / n)
                            + si as f64 * (bar_w + 0.08)
                            + (plot_w / n - bar_w * chart.series.len() as f64) / 2.0;
                        fill_rect(&mut ops, x, base_y - bh, bar_w, bh, color, h_in);
                    }
                }
                for (li, label) in chart.labels.iter().enumerate() {
                    draw_text(
                        &mut ops,
                        label,
                        1.0 + li as f64 * (plot_w / n) + 0.1,
                        base_y + 0.15,
                        12.0,
                        false,
                        &deck.theme.fg,
                        h_in,
                    );
                }
                draw_text(
                    &mut ops,
                    &format!(
                        "Chart: {} ({} series) — basic PDF preview; open the .pptx for the real chart",
                        chart.chart_type,
                        chart.series.len()
                    ),
                    0.8,
                    6.9,
                    10.0,
                    false,
                    &deck.theme.fg,
                    h_in,
                );
            }
            Slide::Blank { shapes } => {
                for shape in shapes {
                    match shape {
                        Shape::Rect { x, y, w, h, fill } | Shape::Ellipse { x, y, w, h, fill } => {
                            fill_rect(&mut ops, *x, *y, *w, *h, fill, h_in);
                        }
                        Shape::Text {
                            x,
                            y,
                            text,
                            size,
                            bold,
                            color,
                            ..
                        } => {
                            let col = color.clone().unwrap_or_else(|| deck.theme.fg.clone());
                            let mut yy = *y;
                            for line in text.split('\n') {
                                draw_text(&mut ops, line, *x, yy, *size, *bold, &col, h_in);
                                yy += *size as f64 / 72.0 * 1.2;
                            }
                        }
                    }
                }
            }
        }
        pages.push(ops);
    }

    let bytes = paper::render(pages, pt(w_in), pt(h_in))?;
    std::fs::write(output, &bytes)
        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::parse_deck;

    #[test]
    fn pdf_export_writes_a_pdf() {
        let deck = parse_deck(&crate::deck::template("pitch").unwrap()).unwrap();
        let out = std::env::temp_dir().join("deckit-test-export.pdf");
        let _ = std::fs::remove_file(&out);
        let bytes = export_pdf(&deck, &out).unwrap();
        assert!(bytes > 1000, "pdf too small: {bytes}");
        let head = std::fs::read(&out).unwrap();
        assert_eq!(&head[..5], b"%PDF-");
        let _ = std::fs::remove_file(&out);
    }
}
