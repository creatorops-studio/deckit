# deckit — Free Open-Source Slide Deck Compiler CLI for AI Agents

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.88%2B-orange.svg)](https://www.rust-lang.org/)

deckit — PowerPoint for AI Agents: Build a full pitch deck from one JSON spec. Skip fragile python-pptx scripts and manual formatting—generate a valid .pptx in one command with 2.4x fewer tokens. Offline, fast, and free.

> **Why this exists:** every AI coding agent can write a python-pptx script — and then spend 10 more turns debugging it (wrong slide size, a chart that won't open, a table with ragged rows, text spilling off the slide). `deckit` turns that job into one JSON file and one command, with a validator that tells the agent exactly what's wrong with a deck instead of letting it guess.

Made by [CreatorOps Studio](https://creatorops-studio.pages.dev) — free tools for AI agents. Product page: [creatorops-studio.pages.dev/products/deckit](https://creatorops-studio.pages.dev/products/deckit).

## Quickstart (1 minute)

```sh
cargo install --git https://github.com/creatorops-studio/deckit

# 1. Start from a template
deckit template pitch > deck.json

# 2. Check the deck before you build it
deckit validate deck.json

# 3. Build a valid .pptx
deckit build deck.json -o deck.pptx

# 4. Preview as PDF (basic renderer — open the .pptx for the real thing)
deckit pdf deck.json -o deck.pdf
```

Or download the ready-made Linux x86_64 binary from the [latest release](https://github.com/creatorops-studio/deckit/releases). (`cargo install deckit` from crates.io is coming once the crate is published.)

`deck.json` (the whole 5-slide pitch deck — 359 tokens, measured):

```json
{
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
}
```

## MCP setup (Claude Code, Cursor, Codex)

Add this to your MCP config and the agent gets four tools — `build_deck`, `validate_deck`, `list_templates`, `export_pdf` — no Python, no browser, no cloud:

```json
{
  "mcpServers": {
    "deckit": {
      "command": "deckit",
      "args": ["mcp"]
    }
  }
}
```

Example agent flow: `list_templates` → write a deck spec (359 tokens, measured) → `validate_deck` → `build_deck`. Compare that with the agent hand-writing a python-pptx script (860 tokens, measured — plus debug loops) — see [Benchmarks](#benchmarks).

## What the free version does (80% of a real deck tool)

| Feature | Free |
|---|---|
| Build valid .pptx from a JSON deck spec (title / bullets / text / table / bar chart / blank shapes) | ✅ |
| Themes (background, foreground, accent, font), 16:9 and 4:3 | ✅ |
| Validator: text-overflow estimates, ragged tables, chart length mismatch, bad colors, shapes off-slide, empty decks | ✅ |
| Validate-before-build gate: error-level issues refuse the build and write nothing (rollback, not a broken .pptx) | ✅ |
| PDF preview export (basic renderer) | ✅ |
| MCP server (stdio, 4 tools) | ✅ |
| Offline, single static binary | ✅ |

**The 20% deliberately left out** (not hidden — stated here on purpose):
- Animations, SmartArt, designer-grade templates (the hard aesthetic part)
- Multi-series chart types beyond bar (line/pie), images inside slides
- Batch builds across many decks, template packs, brand kits, Cloud API — planned **Pro** ($10–29/month, coming later)

## Comparison

| | deckit | python-pptx (Python) | LibreOffice headless | PowerPoint |
|---|---|---|---|---|
| Offline | ✅ | ✅ | ✅ | ✅ |
| Single static binary | ✅ (measured below) | ❌ needs Python | ❌ ~hundreds of MB | ❌ |
| Rust | ✅ | ❌ | ❌ | ❌ |
| MCP server for AI agents | ✅ | ❌ | ❌ | ❌ |
| Validate-before-build (machine-readable) | ✅ | ❌ | ❌ | ❌ |
| Price | Free (MIT) | Free (MIT) | Free | Paid |
| Token cost to build one 5-slide deck | 359 tokens (deck spec, measured) | 860 tokens (script, measured) | N/A (not agent-callable) | N/A |

Honest note: this niche is **occupied** — `ppt-rs` already ships an MCP server, SlideForge sells slides at $0.05/slide with a native MCP, and Presenton is open-source with ~12k stars. deckit does not claim an empty niche. Its edge is the Forma-style small DSL + validate/rollback + offline single binary: one JSON spec, one command, a .pptx that opens in PowerPoint and LibreOffice without repair.

## Benchmarks

Measured on this machine with `deckit benchmark` (Linux x86_64, release build, 5 Dec 2026). Timings are 3 runs of building the 5-slide sample deck (`examples/deck.json`); the range is shown — timings bounce run to run on this shared VM, the token ratio does not. Method: tokens ≈ characters / 4 (standard approximation); the python-pptx script is the canonical script an agent would write for the same deck, kept verbatim in `src/bench.rs` so the comparison is reproducible. The .pptx was verified end to end: LibreOffice headless converts it to a 5-page PDF with no repair warning (see `tests/cli.rs`).

<!-- BENCHMARK:BEGIN — filled in from a real `benchmark` run before push; never hand-edited -->
| Metric | Measured |
|---|---|
| Build 5-slide deck (3 runs) | 2.8–8.9 ms (3 runs: 8.91, 4.17, 2.79) |
| Binary size (release, stripped) | 3,830,240 B (3.65 MiB) |
| Peak RSS | 4,776 KB (~4.7 MB) |
| Token saving vs python-pptx script | 2.4× (deck spec 359 tokens vs python-pptx script 860 tokens) |
<!-- BENCHMARK:END -->

Honest note on the 2.4×: it is **below the 3× target** we set for ourselves. The deck spec is still much shorter to write than the script, and the real-world saving is larger once you count the debug loops a python-pptx script usually needs — but those loops are not in the measured number, and we do not claim them as one.

## Demo

<!-- Demo GIF: build the sample deck from the terminal, ≤ 60 s. Recorded with vhs 2.0.0 from demo/demo.tape on 5 Dec 2026. -->
![demo](demo/demo.gif)

Or run the demo yourself — it is a script, not a video:

```sh
./demo/demo.sh
```

## Pro (coming later)

Free builds one deck at a time. Pro ($10–29/month) will add the things teams pay for: **template packs** (investor, sales, board decks, pre-checked), **brand kits**, **batch builds**, and a **Cloud API** for agents that cannot run a local binary. Free stays free and stays offline — Pro never takes features away from it.

## Anti-REA note

The free core is open source, so there is nothing to steal from it by reverse engineering — what we protect is the future Pro license check and Pro assets, which live server-side. The release binary is still hardened with the free layers from our [ANTI-REA kit](https://github.com/creatorops-studio/deckit/blob/main/docs/ANTI-REA.md): stripped symbols, `lto = "fat"`, `codegen-units = 1`, no secrets in the binary. Honest limit: no measure makes a binary impenetrable — the goal is to raise the cost of automated reverse engineering above the value of cloning it.

## Contributing

Issues and pull requests welcome. Please run `cargo test` and `cargo fmt --check` before submitting. Security issues: do not open a public issue — see `SECURITY.md`.

## License

MIT — see [LICENSE](LICENSE).

---

**GitHub topics (20):** `pptx`, `powerpoint`, `slide-deck`, `pitch-deck`, `presentation`, `deck-compiler`, `cli`, `rust`, `mcp`, `model-context-protocol`, `claude-code`, `ai-agents`, `slides`, `open-source`, `offline`, `command-line`, `rust-cli`, `document-automation`, `python-pptx-alternative`, `headless`
