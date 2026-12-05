//! Integration tests: build real decks, check the .pptx opens in a real
//! application (LibreOffice headless, if installed), and check the CLI
//! end to end.

use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_deckit"))
}

fn deck_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("deck.json")
}

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("deckit-it-{name}"));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn build_pitch_deck_and_check_zip() {
    let out = tmp("pitch.pptx");
    let status = Command::new(bin())
        .args(["build", deck_path().to_str().unwrap(), "-o", out.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out.exists());
    let bytes = std::fs::read(&out).unwrap();
    // ZIP magic.
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
    for want in [
        "[Content_Types].xml",
        "ppt/presentation.xml",
        "ppt/slides/slide1.xml",
        "ppt/slides/slide5.xml",
        "ppt/charts/chart1.xml",
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
    ] {
        assert!(names.iter().any(|n| n == want), "missing {want}");
    }
    let _ = std::fs::remove_file(&out);
}

#[test]
fn build_refuses_ragged_table_and_writes_nothing() {
    let dir = std::env::temp_dir().join("deckit-it-ragged");
    let _ = std::fs::create_dir_all(&dir);
    let spec = dir.join("bad.json");
    std::fs::write(
        &spec,
        r#"{"title":"Bad","slides":[{"layout":"table","title":"T","rows":[["a","b"],["only"]]}]}"#,
    )
    .unwrap();
    let out = dir.join("bad.pptx");
    let _ = std::fs::remove_file(&out);
    let output = Command::new(bin())
        .args(["build", spec.to_str().unwrap(), "-o", out.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!output.status.success(), "ragged table must refuse");
    assert!(!out.exists(), "refused build must not create an output file");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("refusing to build"), "{stderr}");
}

#[test]
fn validate_reports_json() {
    let output = Command::new(bin())
        .args(["validate", deck_path().to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let v: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(v["slide_count"], 5);
    assert_eq!(v["summary"]["errors"], 0);
}

#[test]
fn pdf_export_writes_valid_pdf() {
    let out = tmp("pitch.pdf");
    let status = Command::new(bin())
        .args(["pdf", deck_path().to_str().unwrap(), "-o", out.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());
    let head = std::fs::read(&out).unwrap();
    assert_eq!(&head[..5], b"%PDF-");
    let _ = std::fs::remove_file(&out);
}

#[test]
fn libreoffice_opens_the_pptx() {
    // Strongest check we can run locally: LibreOffice headless converts
    // the .pptx to PDF. A malformed package fails here (or produces a
    // repair warning). Skipped silently if soffice is not installed.
    if Command::new("soffice").arg("--version").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join("deckit-it-lo");
    let _ = std::fs::create_dir_all(&dir);
    let pptx = dir.join("pitch.pptx");
    let status = Command::new(bin())
        .args(["build", deck_path().to_str().unwrap(), "-o", pptx.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(status.success());
    let out = Command::new("soffice")
        .args([
            "--headless",
            "--convert-to",
            "pdf",
            "--outdir",
            dir.to_str().unwrap(),
            pptx.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "soffice failed: {}", String::from_utf8_lossy(&out.stderr));
    let pdf = dir.join("pitch.pdf");
    assert!(pdf.exists(), "LibreOffice did not produce a PDF");
    let bytes = std::fs::read(&pdf).unwrap();
    assert!(bytes.len() > 2000, "converted PDF suspiciously small");
    // The converted PDF must have 5 pages (one per slide).
    let text = String::from_utf8_lossy(&bytes);
    let pages = text.matches("/Type /Page").count() + text.matches("/Type/Page").count();
    assert!(pages >= 5, "expected 5 pages in converted PDF, found {pages}");
}
