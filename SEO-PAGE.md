# SEO page content — deckit (for https://creatorops-studio.pages.dev/products/deckit)
# Prepared by the free-round builder. The SEO team adds this page to the
# website AFTER the repo is live. Do not publish before the repo exists.

## Page meta
- Slug: /products/deckit
- Title: deckit — Free Open-Source Slide Deck Compiler CLI for AI Agents | CreatorOps Studio
- Meta description: Build valid .pptx pitch decks from one JSON spec with a free offline Rust CLI. MCP server for Claude Code, Cursor & Codex. No cloud, no API key. MIT licensed.
- Keywords: pptx cli, slide deck compiler, pitch deck generator, build pptx from json, powerpoint cli, pptx rust, mcp pptx, claude code slides
- Canonical: https://creatorops-studio.pages.dev/products/deckit
- Repo: https://github.com/creatorops-studio/deckit

## JSON-LD (SoftwareApplication)
```json
{
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  "name": "deckit",
  "applicationCategory": "DeveloperApplication",
  "operatingSystem": "Windows, macOS, Linux",
  "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
  "license": "https://opensource.org/licenses/MIT",
  "programmingLanguage": "Rust",
  "url": "https://creatorops-studio.pages.dev/products/deckit",
  "downloadUrl": "https://github.com/creatorops-studio/deckit",
  "softwareVersion": "0.1.0",
  "description": "Free open-source slide deck compiler CLI for AI agents — build valid .pptx pitch decks from one JSON spec, offline, in Rust. MCP server included."
}
```

## H1
deckit — Free Open-Source Slide Deck Compiler CLI for AI Agents

## Intro (answers the search query in the first paragraph — OPTIMIZED hook, boss chốt 5 Dec 2026 17:00, use verbatim)
deckit — PowerPoint for AI Agents: Build a full pitch deck from one JSON spec. Skip fragile python-pptx scripts and manual formatting—generate a valid .pptx in one command with 2.4x fewer tokens. Offline, fast, and free.

## H2 sections
### One JSON spec, one valid .pptx
Title, bullets, text, tables, bar charts and free-form shapes — declared in one JSON file, built in one command. No PowerPoint, no LibreOffice, no Python.

### A validator that talks to your agent
`validate` reports text-overflow estimates, ragged tables, chart length mismatches, bad colors and shapes off-slide — as machine-readable JSON the agent can act on. Error-level issues refuse the build entirely, so a broken deck is never shipped.

### Built for AI agents first
MCP server with four tools (`build_deck`, `validate_deck`, `list_templates`, `export_pdf`). A 5-slide deck that used to cost an agent 860 tokens of hand-written python-pptx script now costs 359 tokens of JSON (2.4× saving, measured — see the repo README for the full benchmark). Honest note: 2.4× is below our 3× target, and we say so in the README.

### Free, offline, MIT
Single static binary, no cloud, no account. Free core is 80% of a real deck tool; Pro (coming later, $10–29/month) adds template packs, brand kits, batch builds and a Cloud API.

## FAQ (for the page + AI search)
- **Is deckit really free?** Yes — MIT licensed, free core forever. Pro is a separate paid tier for templates/batch/API features.
- **Does it work offline?** Yes. 100% local; no network calls at all in the free build.
- **Does the .pptx open in PowerPoint?** Yes — it is a standard ECMA-376 package, verified end to end by converting it with LibreOffice headless (5 slides, no repair warning).
- **Does it do animations or SmartArt?** No — those are the 20% deliberately left out of the free version.
- **How do I use it with Claude Code?** Add the MCP server block from the repo README to your MCP config; the agent gets `build_deck`, `validate_deck`, `list_templates`, `export_pdf`.

## Screenshots / media to capture for the page
- Terminal: `validate` + `build` output on the sample pitch deck (examples/deck.json).
- The built deck opened in LibreOffice Impress (screenshot of the title slide).
- Architecture diagram (optional): agent -> MCP -> deckit -> deck.pptx.
