//! deckit — Free Open-Source Slide Deck Compiler CLI for AI Agents.
//!
//! Build a valid .pptx pitch deck from one JSON spec in one command — no
//! PowerPoint, no LibreOffice, no cloud, no API key. Built in Rust.
//! Ships with an MCP server for Claude Code, Cursor, and Codex. Offline,
//! except for the future Pro license check (not in this free build).

mod bench;
mod deck;
mod mcp;
mod pdf;
mod paper;
mod pptx;
mod text_width;
mod validate;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "deckit",
    version,
    about = "Free open-source slide deck compiler CLI for AI agents — build valid .pptx pitch decks from one JSON spec, offline, in Rust. MCP server included.",
    long_about = "deckit builds a valid .pptx pitch deck from one JSON deck spec — text, shapes, tables and bar charts — headless, offline, no cloud, no API key.\n\nFree core (80% of a real deck tool): title / bullets / text / table / chart / blank layouts, theme, 16:9 and 4:3, validate-before-build (text overflow, ragged tables, chart mismatch, bad colors, shapes off-slide), PDF preview export, and an MCP server (stdio, 4 tools).\n\nNot in free: animation, SmartArt, designer-grade templates, brand kits, batch builds, Cloud API (planned Pro, $10-29/month)."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Build a valid .pptx from a deck-spec JSON file. Validates first
    /// and refuses error-level issues (nothing is written on refusal).
    Build {
        /// Deck-spec JSON file.
        deck: PathBuf,
        /// Output .pptx path.
        #[arg(long, short)]
        output: PathBuf,
    },
    /// Run the deck validator: text overflow, ragged tables, chart
    /// mismatch, bad colors, shapes off-slide. Machine-readable with --json.
    Validate {
        /// Deck-spec JSON file.
        deck: PathBuf,
        /// Print machine-readable JSON instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// Print a built-in deck template as JSON (pitch, title, bullets,
    /// chart, blank). No argument lists the template names.
    Template {
        /// Template name.
        name: Option<String>,
    },
    /// Render a deck-spec JSON file to a PDF (basic preview renderer).
    Pdf {
        /// Deck-spec JSON file.
        deck: PathBuf,
        /// Output .pdf path.
        #[arg(long, short)]
        output: PathBuf,
    },
    /// Start the MCP server on stdio (for Claude Code, Cursor, Codex).
    Mcp,
    /// Measure build timings, binary size, peak RSS and the token saving
    /// vs the canonical python-pptx script for the same deck. Numbers are
    /// measured on this machine, not copied from marketing.
    Benchmark {
        /// Deck-spec JSON file (default: examples/deck.json).
        deck: Option<PathBuf>,
    },
}

fn main() {
    let cli = Cli::parse();
    let code = match run(cli.command) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(cmd: Commands) -> Result<(), String> {
    match cmd {
        Commands::Build { deck, output } => {
            deck::check_destination(&deck, &output)?;
            let deck = deck::load_deck(&deck)?;
            let bytes = pptx::build_to_file(&deck, &output)?;
            println!("wrote {} ({} slides, {} bytes)", output.display(), deck.slides.len(), bytes);
        }
        Commands::Validate { deck, json } => {
            let deck = deck::load_deck(&deck)?;
            let report = validate::validate(&deck);
            if json {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                for i in &report.issues {
                    let sev = match i.severity {
                        validate::Severity::Error => "ERROR",
                        validate::Severity::Warning => "WARN ",
                        validate::Severity::Info => "INFO ",
                    };
                    println!(
                        "[{}] {} slide {} — {}",
                        sev,
                        i.code,
                        i.slide.map(|s| s.to_string()).unwrap_or_else(|| "-".into()),
                        i.message
                    );
                    println!("       suggestion: {}", i.suggestion);
                }
                println!(
                    "{} slide(s): {} error(s), {} warning(s), {} info",
                    report.slide_count,
                    report.summary.errors,
                    report.summary.warnings,
                    report.summary.info
                );
                for note in &report.pro_notes {
                    println!("pro note: {note}");
                }
            }
        }
        Commands::Template { name } => match name {
            None => {
                println!("templates: {}", deck::template_names().join(", "));
                println!("usage: deckit template <name>  (prints the template as JSON)");
            }
            Some(n) => match deck::template(&n) {
                Some(text) => println!("{text}"),
                None => {
                    return Err(format!(
                        "unknown template '{n}' (try: {})",
                        deck::template_names().join(", ")
                    ));
                }
            },
        },
        Commands::Pdf { deck, output } => {
            deck::check_destination(&deck, &output)?;
            let deck = deck::load_deck(&deck)?;
            let report = validate::validate(&deck);
            if report.summary.errors > 0 {
                return Err(format!(
                    "validation found {} error(s); refusing to export. Run `deckit validate {}` for details.",
                    report.summary.errors,
                    deck.title
                ));
            }
            let bytes = pdf::export_pdf(&deck, &output)?;
            println!("wrote {} ({} slides, {} bytes)", output.display(), deck.slides.len(), bytes);
        }
        Commands::Mcp => mcp::run(),
        Commands::Benchmark { deck } => {
            let path = match deck {
                Some(file) => file,
                None => std::env::current_exe().map_err(|e| e.to_string())?.parent().ok_or("no executable directory")?.join("../../free/examples").join("deck.json"),
            };
            let b = bench::run(&path)?;
            println!("{}", serde_json::to_string_pretty(&b).unwrap());
        }
    }
    Ok(())
}
