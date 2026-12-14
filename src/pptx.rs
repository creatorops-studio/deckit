//! Hand-rolled .pptx writer (ECMA-376 / ISO/IEC 29500, ZIP + XML).
//!
//! No OOXML library dependency on purpose: the package is a small set of
//! deterministic XML parts, and writing them directly keeps the binary
//! tiny and the output fully under our control. Every part is generated
//! from the deck spec; user text is XML-escaped. Output is written to a
//! temp file first and renamed into place by the caller (validate +
//! rollback: a failed build never leaves a half-written .pptx behind).
//!
//! Validated end to end with LibreOffice headless (`soffice --convert-to
//! pdf`) in the integration tests — a .pptx that LibreOffice cannot open
//! without repair fails the test suite.

use crate::deck::{hex_color, ChartSeries, Deck, Shape, Slide};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

fn emu(inches: f64) -> i64 {
    (inches * 914400.0).round() as i64
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters and the two noncharacters U+FFFE/U+FFFF
            // are not valid in XML 1.0 content — neutralise them.
            c if ((c as u32) < 0x20 && c != '\t' && c != '\n' && c != '\r')
                || c == '\u{FFFE}'
                || c == '\u{FFFF}' =>
            {
                out.push(' ');
            }
            c => out.push(c),
        }
    }
    out
}

fn solid_fill(hex: &str) -> String {
    format!("<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>", hex_color(hex))
}

/// One text run: <a:r><a:rPr .../><a:t>text</a:t></a:r>
fn run_xml(text: &str, size_pt: f32, bold: bool, color: &str, font: &str) -> String {
    let sz = (size_pt * 100.0).round() as i64;
    let b = if bold { " b=\"1\"" } else { "" };
    format!(
        "<a:r><a:rPr lang=\"en-US\" sz=\"{sz}\"{b}><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:latin typeface=\"{}\"/></a:rPr><a:t>{}</a:t></a:r>",
        hex_color(color),
        esc(font),
        esc(text)
    )
}

/// One paragraph: <a:p><a:pPr .../>runs...</a:p>. `bullet` adds a • marker.
///
/// `align` is whitelisted: anything outside l/c/r/ctr falls back to "l".
/// (The validator also rejects a bad align before a build, but this keeps
/// a direct `build_pptx` caller from injecting XML through the attribute.)
fn para_xml(
    texts: &[(String, f32, bool, String)],
    font: &str,
    align: &str,
    bullet: bool,
    space_before_pt: Option<f32>,
) -> String {
    let mut s = String::from("<a:p>");
    let align = match align {
        "l" | "c" | "r" | "ctr" => align,
        _ => "l",
    };
    let mut ppr = format!("<a:pPr algn=\"{align}\"");
    if let Some(sp) = space_before_pt {
        ppr.push_str(&format!(" spcBef=\"{}\"", (sp * 100.0).round() as i64));
    }
    if bullet {
        ppr.push_str(" marL=\"228600\" indent=\"-228600\"><a:buChar char=\"•\"/>");
    } else {
        ppr.push('>');
    }
    ppr.push_str("</a:pPr>");
    s.push_str(&ppr);
    for (t, size, bold, color) in texts {
        s.push_str(&run_xml(t, *size, *bold, color, font));
    }
    s.push_str("</a:p>");
    s
}

fn txbody_xml(paragraphs: &[String], anchor: &str, wrap: bool) -> String {
    let wrap_attr = if wrap { "wrap=\"square\"" } else { "wrap=\"none\"" };
    let mut s = format!(
        "<p:txBody><a:bodyPr {wrap_attr} anchor=\"{anchor}\"><a:normAutofit/></a:bodyPr><a:lstStyle/>"
    );
    for p in paragraphs {
        s.push_str(p);
    }
    s.push_str("</p:txBody>");
    s
}

fn textbox_xml(
    id: u32,
    name: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    body: &str,
) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr>{body}</p:sp>",
        emu(x),
        emu(y),
        emu(w),
        emu(h)
    )
}

fn shape_xml(id: u32, name: &str, x: f64, y: f64, w: f64, h: f64, fill: &str, prst: &str) -> String {
    format!(
        "<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>{}</p:spPr></p:sp>",
        emu(x),
        emu(y),
        emu(w),
        emu(h),
        solid_fill(fill)
    )
}

fn graphic_frame_xml(id: u32, name: &str, x: f64, y: f64, w: f64, h: f64, inner: &str) -> String {
    format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></p:xfrm>{inner}</p:graphicFrame>",
        emu(x),
        emu(y),
        emu(w),
        emu(h)
    )
}

fn table_xml(rows: &[Vec<String>], x: f64, y: f64, w: f64, h: f64, deck: &Deck) -> String {
    let cols = rows.first().map(|r| r.len()).unwrap_or(0).max(1);
    let col_w = emu(w) / cols as i64;
    let row_h = emu(h) / rows.len().max(1) as i64;
    let mut grid = String::from("<a:tblGrid>");
    for _ in 0..cols {
        grid.push_str(&format!("<a:gridCol w=\"{col_w}\"/>"));
    }
    grid.push_str("</a:tblGrid>");
    let mut body = String::new();
    for (ri, row) in rows.iter().enumerate() {
        let header = ri == 0;
        body.push_str(&format!("<a:tr h=\"{row_h}\">"));
        for cell in row {
            let fill = if header {
                deck.theme.accent.clone()
            } else if ri % 2 == 0 {
                "#FFFFFF".to_string()
            } else {
                "#F1F5F9".to_string()
            };
            let color = if header { crate::deck::header_ink(&deck.theme.accent) } else { "#0F172A" };
            let p = para_xml(
                &[(cell.clone(), 14.0, header, color.to_string())],
                &deck.theme.font,
                "l",
                false,
                None,
            );
            body.push_str(&format!(
                "<a:tc><a:txBody><a:bodyPr/><a:lstStyle/>{p}</a:txBody><a:tcPr marL=\"91440\" marR=\"91440\" marT=\"45720\" marB=\"45720\">{}</a:tcPr></a:tc>",
                solid_fill(&fill)
            ));
        }
        body.push_str("</a:tr>");
    }
    let inner = format!(
        "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><a:tbl><a:tblPr firstRow=\"1\" bandRow=\"1\"/>{grid}{body}</a:tbl></a:graphicData></a:graphic>"
    );
    graphic_frame_xml(10, "Table", x, y, w, h, &inner)
}

const CHART_PALETTE: [&str; 5] = ["#38BDF8", "#F59E0B", "#10B981", "#EF4444", "#8B5CF6"];

/// Excel-style column letters for a 0-based column index: 0 -> "A",
/// 25 -> "Z", 26 -> "AA". (The old code did `(b'B' + si) as char`,
/// which produced "[" and worse past 25 series — an invalid reference.)
fn excel_col(mut idx: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (idx % 26) as u8) as char);
        idx /= 26;
        if idx == 0 {
            break;
        }
        idx -= 1;
    }
    s
}

fn chart_xml(title: &str, labels: &[String], series: &[ChartSeries], chart_no: usize) -> String {
    let mut sers = String::new();
    for (si, ser) in series.iter().enumerate() {
        let col_letter = excel_col(si + 1);
        let n = labels.len();
        let mut cats = String::new();
        cats.push_str(&format!(
            "<c:strRef><c:f>Sheet1!$A$2:$A${}</c:f><c:strCache><c:ptCount val=\"{n}\"/>",
            n + 1
        ));
        for (i, l) in labels.iter().enumerate() {
            cats.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{}</c:v></c:pt>", esc(l)));
        }
        cats.push_str("</c:strCache></c:strRef>");
        let mut vals = String::new();
        vals.push_str(&format!(
            "<c:numRef><c:f>Sheet1!${col_letter}$2:${col_letter}${}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{n}\"/>",
            n + 1
        ));
        for (i, v) in ser.values.iter().enumerate() {
            vals.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>"));
        }
        vals.push_str("</c:numCache></c:numRef>");
        let color = CHART_PALETTE[si % CHART_PALETTE.len()];
        sers.push_str(&format!(
            "<c:ser><c:idx val=\"{si}\"/><c:order val=\"{si}\"/><c:tx><c:strRef><c:f>Sheet1!${col_letter}$1</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>{}</c:v></c:pt></c:strCache></c:strRef></c:tx><c:spPr>{}</c:spPr><c:cat>{cats}</c:cat><c:val>{vals}</c:val></c:ser>",
            esc(&ser.name),
            solid_fill(color)
        ));
    }
    let _ = chart_no;
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"{NS_C}\" xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\"><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"1400\" b=\"1\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:defRPr></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"1400\" b=\"1\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout/><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{sers}<c:gapWidth val=\"150\"/><c:axId val=\"1\"/><c:axId val=\"2\"/></c:barChart><c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr><c:crossAx val=\"2\"/><c:crosses val=\"autoZero\"/><c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:numFmt formatCode=\"General\" sourceLinked=\"0\"/><c:tickLblPos val=\"nextTo\"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr><c:crossAx val=\"1\"/><c:crosses val=\"autoZero\"/></c:valAx></c:plotArea><c:plotVisOnly val=\"1\"/></c:chart><c:externalData r:id=\"rId1\"/></c:chartSpace>",
        esc(title)
    )
}

/// Minimal .xlsx workbook holding the chart data (sharedStrings + one sheet).
fn chart_workbook_xml(labels: &[String], series: &[ChartSeries]) -> String {
    let mut strings: Vec<String> = Vec::new();
    let idx_of = |s: &str, strings: &mut Vec<String>| -> usize {
        if let Some(i) = strings.iter().position(|x| x == s) {
            i
        } else {
            strings.push(s.to_string());
            strings.len() - 1
        }
    };
    // Collect in deterministic order: series names first, then labels.
    let mut ser_idx: Vec<usize> = Vec::new();
    for ser in series {
        ser_idx.push(idx_of(&ser.name, &mut strings));
    }
    let mut lab_idx: Vec<usize> = Vec::new();
    for l in labels {
        lab_idx.push(idx_of(l, &mut strings));
    }
    let mut ss = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{}\" uniqueCount=\"{}\">",
        ser_idx.len() + lab_idx.len(),
        strings.len()
    );
    for s in &strings {
        ss.push_str(&format!("<si><t>{}</t></si>", esc(s)));
    }
    ss.push_str("</sst>");
    let mut rows = String::new();
    // Header row: A1 empty, B1.. series names.
    rows.push_str("<row r=\"1\">");
    for (si, i) in ser_idx.iter().enumerate() {
        let col = excel_col(si + 1);
        rows.push_str(&format!(
            "<c r=\"{col}1\" t=\"s\"><v>{i}</v></c>"
        ));
    }
    rows.push_str("</row>");
    for (ri, _) in labels.iter().enumerate() {
        let r = ri + 2;
        rows.push_str(&format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"s\"><v>{}</v></c>", lab_idx[ri]));
        for (si, ser) in series.iter().enumerate() {
            let col = excel_col(si + 1);
            rows.push_str(&format!(
                "<c r=\"{col}{r}\"><v>{}</v></c>",
                ser.values[ri]
            ));
        }
        rows.push_str("</row>");
    }
    let sheet = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>{rows}</sheetData></worksheet>"
    );
    let workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{NS_R}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    // Pack the three xlsx parts into one marker-separated blob the caller
    // splits: workbook \u{1} sheet \u{1} sharedStrings. (Kept internal.)
    format!("{workbook}\u{1}{sheet}\u{1}{ss}")
}

fn slide_xml(deck: &Deck, slide: &Slide, chart_no: Option<usize>) -> String {
    let w = deck.slide_width_in();
    let h = deck.slide_height_in();
    let font = &deck.theme.font;
    let fg = &deck.theme.fg;
    let accent = &deck.theme.accent;
    let mut shapes = String::new();
    let mut id = 2u32;
    // Accent bar across the top of every content slide.
    let add_accent_bar = |shapes: &mut String, id: &mut u32| {
        shapes.push_str(&shape_xml(*id, "AccentBar", 0.0, 0.0, w, 0.12, accent, "rect"));
        *id += 1;
    };
    let title_block = |shapes: &mut String, id: &mut u32, title: &str| {
        let p = para_xml(
            &[(title.to_string(), 32.0, true, fg.clone())],
            font,
            "l",
            false,
            None,
        );
        let body = txbody_xml(&[p], "t", true);
        shapes.push_str(&textbox_xml(*id, "Title", 0.6, 0.45, w - 1.2, 0.95, &body));
        *id += 1;
    };

    match slide {
        Slide::Title { title, subtitle } => {
            let p = para_xml(
                &[(title.clone(), 44.0, true, fg.clone())],
                font,
                "ctr",
                false,
                None,
            );
            let body = txbody_xml(&[p], "ctr", true);
            shapes.push_str(&textbox_xml(id, "Title", 1.0, 2.55, w - 2.0, 1.7, &body));
            id += 1;
            if let Some(sub) = subtitle {
                let p = para_xml(
                    &[(sub.clone(), 20.0, false, fg.clone())],
                    font,
                    "ctr",
                    false,
                    None,
                );
                let body = txbody_xml(&[p], "ctr", true);
                shapes.push_str(&textbox_xml(id, "Subtitle", 1.5, 4.45, w - 3.0, 0.9, &body));
                id += 1;
            }
            shapes.push_str(&shape_xml(
                id,
                "AccentBar",
                w / 2.0 - 1.0,
                2.25,
                2.0,
                0.08,
                accent,
                "rect",
            ));
        }
        Slide::Bullets { title, bullets } => {
            add_accent_bar(&mut shapes, &mut id);
            title_block(&mut shapes, &mut id, title);
            let mut paras = Vec::new();
            for b in bullets {
                paras.push(para_xml(
                    &[(b.clone(), 20.0, false, fg.clone())],
                    font,
                    "l",
                    true,
                    Some(10.0),
                ));
            }
            let body = txbody_xml(&paras, "t", true);
            shapes.push_str(&textbox_xml(id, "Bullets", 0.8, 1.7, w - 1.6, h - 2.2, &body));
        }
        Slide::Text { title, body } => {
            add_accent_bar(&mut shapes, &mut id);
            title_block(&mut shapes, &mut id, title);
            let mut paras = Vec::new();
            for line in body.split('\n') {
                paras.push(para_xml(
                    &[(line.to_string(), 18.0, false, fg.clone())],
                    font,
                    "l",
                    false,
                    Some(6.0),
                ));
            }
            let b = txbody_xml(&paras, "t", true);
            shapes.push_str(&textbox_xml(id, "Body", 0.8, 1.7, w - 1.6, h - 2.2, &b));
        }
        Slide::Table { title, rows } => {
            add_accent_bar(&mut shapes, &mut id);
            title_block(&mut shapes, &mut id, title);
            shapes.push_str(&table_xml(rows, 0.8, 1.7, w - 1.6, h - 2.2, deck));
        }
        Slide::Chart { title, chart } => {
            add_accent_bar(&mut shapes, &mut id);
            title_block(&mut shapes, &mut id, title);
            let inner = format!(
                "<a:graphic><a:graphicData uri=\"{NS_C}\"><c:chart xmlns:c=\"{NS_C}\" xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" r:id=\"rId2\"/></a:graphicData></a:graphic>"
            );
            let _ = chart_no;
            shapes.push_str(&graphic_frame_xml(10, "Chart", 0.8, 1.7, w - 1.6, h - 2.2, &inner));
            let _ = chart;
        }
        Slide::Blank { shapes: user_shapes } => {
            for shape in user_shapes {
                match shape {
                    Shape::Rect { x, y, w: sw, h: sh, fill } => {
                        shapes.push_str(&shape_xml(id, "Rect", *x, *y, *sw, *sh, fill, "rect"));
                        id += 1;
                    }
                    Shape::Ellipse { x, y, w: sw, h: sh, fill } => {
                        shapes.push_str(&shape_xml(
                            id, "Ellipse", *x, *y, *sw, *sh, fill, "ellipse",
                        ));
                        id += 1;
                    }
                    Shape::Text {
                        x,
                        y,
                        w: sw,
                        h: sh,
                        text,
                        size,
                        bold,
                        color,
                        align,
                    } => {
                        let col = color.clone().unwrap_or_else(|| fg.clone());
                        let mut paras = Vec::new();
                        for line in text.split('\n') {
                            paras.push(para_xml(
                                &[(line.to_string(), *size, *bold, col.clone())],
                                font,
                                align,
                                false,
                                None,
                            ));
                        }
                        let body = txbody_xml(&paras, "t", true);
                        shapes.push_str(&textbox_xml(id, "Text", *x, *y, *sw, *sh, &body));
                        id += 1;
                    }
                }
            }
        }
    }

    let bg = solid_fill(&deck.theme.bg);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sld xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\"><p:cSld><p:bg><p:bgPr>{bg}<a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr><p:transition spd=\"med\"><p:fade thruBlk=\"1\"/></p:transition></p:sld>"
    )
}

fn content_types(deck: &Deck) -> String {
    let mut overrides = String::new();
    overrides.push_str("<Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/presProps.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presProps+xml\"/>");
    overrides.push_str("<Override PartName=\"/ppt/viewProps.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml\"/>");
    overrides.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>");
    overrides.push_str("<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    for i in 1..=deck.slides.len() {
        overrides.push_str(&format!(
            "<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        ));
    }
    let mut chart_no = 0;
    for slide in &deck.slides {
        if let Slide::Chart { .. } = slide {
            chart_no += 1;
            overrides.push_str(&format!(
                "<Override PartName=\"/ppt/charts/chart{chart_no}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>"
            ));
            overrides.push_str(&format!(
                "<Override PartName=\"/ppt/embeddings/Microsoft_Excel_Worksheet{chart_no}.xlsx\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\"/>"
            ));
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{overrides}</Types>"
    )
}

fn presentation_xml(deck: &Deck) -> String {
    let mut ids = String::new();
    for i in 1..=deck.slides.len() {
        ids.push_str(&format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, i + 1));
    }
    let (cx, cy) = if deck.size == "4x3" {
        (9144000, 6858000)
    } else {
        (12192000, 6858000)
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentation xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{cx}\" cy=\"{cy}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>"
    )
}

fn presentation_rels(deck: &Deck) -> String {
    let mut rels = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>"
    );
    for i in 1..=deck.slides.len() {
        rels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{i}.xml\"/>",
            i + 1
        ));
    }
    let theme_id = deck.slides.len() + 2;
    rels.push_str(&format!(
        "<Relationship Id=\"rId{theme_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"theme/theme1.xml\"/><Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps\" Target=\"presProps.xml\"/><Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps\" Target=\"viewProps.xml\"/></Relationships>",
        theme_id + 1,
        theme_id + 2
    ));
    rels
}

fn master_xml(deck: &Deck) -> String {
    let font = esc(&deck.theme.font);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sldMaster xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\"><p:cSld><p:bg><p:bgPr>{}<a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\"><a:defRPr sz=\"3200\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:latin typeface=\"{font}\"/></a:defRPr></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr algn=\"l\" marL=\"0\"><a:defRPr sz=\"1800\"><a:latin typeface=\"{font}\"/></a:defRPr></a:lvl1pPr></p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr sz=\"1800\"><a:latin typeface=\"{font}\"/></a:defRPr></a:defPPr></p:otherStyle></p:txStyles></p:sldMaster>",
        solid_fill(&deck.theme.bg)
    )
}

fn layout_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sldLayout xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\" type=\"blank\" showMasterShapes=\"0\"><p:cSld name=\"Blank\"><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"
    )
}

fn theme_xml() -> String {
    let t = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="deckit theme"><a:themeElements><a:clrScheme name="deckit"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1><a:dk2><a:srgbClr val="1F497D"/></a:dk2><a:lt2><a:srgbClr val="EEECE1"/></a:lt2><a:accent1><a:srgbClr val="38BDF8"/></a:accent1><a:accent2><a:srgbClr val="F59E0B"/></a:accent2><a:accent3><a:srgbClr val="10B981"/></a:accent3><a:accent4><a:srgbClr val="EF4444"/></a:accent4><a:accent5><a:srgbClr val="8B5CF6"/></a:accent5><a:accent6><a:srgbClr val="0F172A"/></a:accent6><a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink></a:clrScheme><a:fontScheme name="deckit"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="deckit"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></a:ln><a:ln w="9525"><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="lt1"/></a:solidFill><a:solidFill><a:schemeClr val="dk1"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"##;
    t.to_string()
}

fn slide_rels(chart_no: Option<usize>) -> String {
    let mut s = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>"
    );
    if let Some(cn) = chart_no {
        s.push_str(&format!("<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart{cn}.xml\"/>"));
    }
    s.push_str("</Relationships>");
    s
}

fn add_file<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    name: &str,
    content: &[u8],
) -> Result<(), String> {
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(name, options)
        .map_err(|e| format!("zip start {name}: {e}"))?;
    zip.write_all(content)
        .map_err(|e| format!("zip write {name}: {e}"))?;
    Ok(())
}

/// Build the full .pptx package bytes for a validated deck.
pub fn build_pptx(deck: &Deck) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        add_file(
            &mut zip,
            "[Content_Types].xml",
            content_types(deck).as_bytes(),
        )?;
        add_file(
            &mut zip,
            "_rels/.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
            )
            .as_bytes(),
        )?;
        let title = esc(&deck.title);
        add_file(
            &mut zip,
            "docProps/core.xml",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{title}</dc:title><dc:creator>deckit</dc:creator><cp:lastModifiedBy>deckit</cp:lastModifiedBy></cp:coreProperties>"
            )
            .as_bytes(),
        )?;
        add_file(
            &mut zip,
            "docProps/app.xml",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>deckit</Application><Slides>{}</Slides></Properties>",
                deck.slides.len()
            )
            .as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/presentation.xml",
            presentation_xml(deck).as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/_rels/presentation.xml.rels",
            presentation_rels(deck).as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/slideMasters/slideMaster1.xml",
            master_xml(deck).as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/slideMasters/_rels/slideMaster1.xml.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme\" Target=\"../theme/theme1.xml\"/></Relationships>"
            )
            .as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/slideLayouts/slideLayout1.xml",
            layout_xml().as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"../slideMasters/slideMaster1.xml\"/></Relationships>"
            )
            .as_bytes(),
        )?;
        add_file(&mut zip, "ppt/theme/theme1.xml", theme_xml().as_bytes())?;
        add_file(
            &mut zip,
            "ppt/presProps.xml",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentationPr xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\"/>"
            )
            .as_bytes(),
        )?;
        add_file(
            &mut zip,
            "ppt/viewProps.xml",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:viewPr xmlns:a=\"{NS_A}\" xmlns:r=\"{NS_R}\" xmlns:p=\"{NS_P}\" lastView=\"sldView\"><p:slideViewPr><p:cSldViewPr><p:guideLst><p:guide orient=\"vert\" pos=\"{}\" /><p:guide orient=\"horz\" pos=\"{}\" /></p:guideLst></p:cSldViewPr></p:slideViewPr></p:viewPr>",
                emu(deck.slide_width_in()) / 2,
                emu(deck.slide_height_in()) / 2
            )
            .as_bytes(),
        )?;

        let mut chart_no = 0usize;
        for (i, slide) in deck.slides.iter().enumerate() {
            let n = i + 1;
            let is_chart = matches!(slide, Slide::Chart { .. });
            let this_chart_no = if is_chart {
                chart_no += 1;
                Some(chart_no)
            } else {
                None
            };
            add_file(
                &mut zip,
                &format!("ppt/slides/slide{n}.xml"),
                slide_xml(deck, slide, this_chart_no).as_bytes(),
            )?;
            add_file(
                &mut zip,
                &format!("ppt/slides/_rels/slide{n}.xml.rels"),
                slide_rels(this_chart_no).as_bytes(),
            )?;
            if let Slide::Chart { chart, .. } = slide {
                let cn = this_chart_no.unwrap();
                add_file(
                    &mut zip,
                    &format!("ppt/charts/chart{cn}.xml"),
                    chart_xml(
                        deck.slide_title(slide).unwrap_or("Chart"),
                        &chart.labels,
                        &chart.series,
                        cn,
                    )
                    .as_bytes(),
                )?;
                // Chart part relationships: the embedded workbook.
                add_file(
                    &mut zip,
                    &format!("ppt/charts/_rels/chart{cn}.xml.rels"),
                    format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"../embeddings/Microsoft_Excel_Worksheet{cn}.xlsx\"/></Relationships>"
                    )
                    .as_bytes(),
                )?;
                // Minimal .xlsx workbook (workbook + sheet + sharedStrings).
                let wb = chart_workbook_xml(&chart.labels, &chart.series);
                let mut parts = wb.split('\u{1}');
                let workbook = parts.next().unwrap_or("");
                let sheet = parts.next().unwrap_or("");
                let shared = parts.next().unwrap_or("");
                let xlsx = build_xlsx(workbook, sheet, shared)?;
                add_file(
                    &mut zip,
                    &format!("ppt/embeddings/Microsoft_Excel_Worksheet{cn}.xlsx"),
                    &xlsx,
                )?;
            }
        }
        zip.finish().map_err(|e| format!("zip finish: {e}"))?;
    }
    Ok(buf.into_inner())
}

/// Pack the three xlsx XML parts into a .xlsx zip.
fn build_xlsx(workbook: &str, sheet: &str, shared: &str) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        add_file(
            &mut zip,
            "[Content_Types].xml",
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/></Types>".as_bytes(),
        )?;
        add_file(
            &mut zip,
            "_rels/.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
            )
            .as_bytes(),
        )?;
        add_file(&mut zip, "xl/workbook.xml", workbook.as_bytes())?;
        add_file(
            &mut zip,
            "xl/_rels/workbook.xml.rels",
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>"
            )
            .as_bytes(),
        )?;
        add_file(&mut zip, "xl/worksheets/sheet1.xml", sheet.as_bytes())?;
        add_file(&mut zip, "xl/sharedStrings.xml", shared.as_bytes())?;
        zip.finish().map_err(|e| format!("xlsx zip finish: {e}"))?;
    }
    Ok(buf.into_inner())
}

/// Build a deck into a .pptx file, atomically: validate first, write to a
/// temp file in the same directory, then rename into place. A failed build
/// never leaves a half-written .pptx behind.
pub fn build_to_file(deck: &Deck, output: &std::path::Path) -> Result<u64, String> {
    let report = crate::validate::validate(deck);
    if report.summary.errors > 0 {
        let first = &report.issues[0];
        return Err(format!(
            "validation found {} error(s); refusing to build. First: [{}] {} — {}",
            report.summary.errors, first.code, first.message, first.suggestion
        ));
    }
    let bytes = build_pptx(deck)?;
    let tmp = output.with_extension("pptx.tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, output).map_err(|e| format!("cannot move into place {}: {e}", output.display()))?;
    Ok(bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::parse_deck;

    fn pitch() -> Deck {
        parse_deck(&crate::deck::template("pitch").unwrap()).unwrap()
    }

    #[test]
    fn pptx_is_a_valid_zip_with_all_parts() {
        let deck = pitch();
        let bytes = build_pptx(&deck).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
        for want in [
            "[Content_Types].xml",
            "ppt/presentation.xml",
            "ppt/slides/slide1.xml",
            "ppt/slides/slide5.xml",
            "ppt/charts/chart1.xml",
            "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        ] {
            assert!(names.iter().any(|n| n == want), "missing {want}: {names:?}");
        }
        // Every XML part must parse as well-formed XML (checked by the
        // integration test with a real parser via LibreOffice too).
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).unwrap();
            if f.name().ends_with(".xml") {
                let mut s = String::new();
                use std::io::Read;
                f.read_to_string(&mut s).unwrap();
                assert!(s.starts_with("<?xml"), "{} is not XML", f.name());
            }
        }
    }

    #[test]
    fn chart_workbook_roundtrip() {
        let deck = pitch();
        let bytes = build_pptx(&deck).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut xlsx = {
            let mut f = zip
                .by_name("ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx")
                .unwrap();
            let mut b = Vec::new();
            use std::io::Read;
            f.read_to_end(&mut b).unwrap();
            b
        };
        let xzip = zip::ZipArchive::new(Cursor::new(std::mem::take(&mut xlsx))).unwrap();
        let names: Vec<String> = xzip.file_names().map(|s| s.to_string()).collect();
        assert!(names.contains(&"xl/worksheets/sheet1.xml".to_string()));
        assert!(names.contains(&"xl/sharedStrings.xml".to_string()));
    }

    #[test]
    fn xml_escape_keeps_user_text_safe() {
        assert_eq!(esc("a & b <c>"), "a &amp; b &lt;c&gt;");
    }

    #[test]
    fn excel_col_letters() {
        assert_eq!(excel_col(0), "A");
        assert_eq!(excel_col(1), "B");
        assert_eq!(excel_col(25), "Z");
        assert_eq!(excel_col(26), "AA");
        assert_eq!(excel_col(27), "AB");
        assert_eq!(excel_col(51), "AZ");
        assert_eq!(excel_col(52), "BA");
    }

    #[test]
    fn bad_align_is_whitelisted_not_injected() {
        // Defense in depth: even a direct build_pptx caller (no validate
        // gate) must not get attacker XML through the align attribute.
        let mut deck = pitch();
        deck.slides.push(Slide::Blank {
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
        let bytes = build_pptx(&deck).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut s = String::new();
        {
            let mut f = zip.by_name("ppt/slides/slide6.xml").unwrap();
            use std::io::Read;
            f.read_to_string(&mut s).unwrap();
        }
        assert!(!s.contains("INJECTED"), "align payload leaked into XML");
        assert!(s.contains("algn=\"l\""), "bad align must fall back to l");
    }

    #[test]
    fn many_series_get_valid_column_refs() {
        // 30 series used to produce column "[" (past Z) — invalid refs.
        let labels = vec!["a".to_string(), "b".to_string()];
        let series: Vec<ChartSeries> = (0..30)
            .map(|i| ChartSeries {
                name: format!("S{i}"),
                values: vec![1.0, 2.0],
            })
            .collect();
        let deck = Deck {
            title: "T".into(),
            size: "16x9".into(),
            theme: crate::deck::Theme::default(),
            slides: vec![Slide::Chart {
                title: "C".into(),
                chart: crate::deck::ChartSpec {
                    chart_type: "bar".into(),
                    labels,
                    series,
                },
            }],
        };
        let bytes = build_pptx(&deck).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut c = String::new();
        {
            let mut f = zip.by_name("ppt/charts/chart1.xml").unwrap();
            use std::io::Read;
            f.read_to_string(&mut c).unwrap();
        }
        assert!(c.contains("Sheet1!$AD$1"), "series 29 must use column AD");
        assert!(!c.contains("Sheet1!$["), "invalid column '[' in chart XML");
    }
}
