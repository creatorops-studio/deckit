# Reddit drafts — deckit
# DRAFT ONLY. DO NOT POST. Posting needs the boss's approval (Reddit
# account u/IKnowSecretOfLife — main chat handles posting).
#
# Rules VERIFIED 5 Dec 2026 by a read-only browser check of the rule
# pages (verbatim) for the subs below. Re-check at posting time; rules change.
# - r/opensource: ALLOWED with conditions (self-promo <10% of posts;
#   repo must have an OSI LICENSE file — MIT, OK; take part in the
#   discussion afterwards; flair "Promotional"). TIMING: the account
#   already has ONE combined promo post for the first 3 tools — do NOT
#   post this deckit post until that post has aged AND the account has
#   made community contributions in between, or the <10% rule breaks.
#   Check the account's promo ratio at posting time. The combined post
#   stays as the first 3 tools only (boss approved it as such) — deckit
#   gets its own LATER post, it is NOT added to the combined post.
# - r/rust: NO standalone showcase now. No "Showcase" flair exists; Rule 7
#   (No Code Dump) + the 4-month rule: this tool launched 5 Dec 2026, so
#   it fails the 4-month condition. Use the combined comment in the
#   weekly "What's Everyone Working on This Week?" thread instead — see
#   REDDIT-DRAFT-COMBINED.md (add deckit to that comment if it is still
#   the same week, otherwise its own short comment). Revisit a standalone
#   post after 4 months of regular development + a full write-up
#   (README does not count).
# - r/powerpoint: RULES NOT CHECKED YET — do NOT post until verified the
#   same way as the others. No draft post below for this sub until then.
#
# The old pattern (r/rust Showcase post, standalone r/opensource post
# right after the combined post) is DROPPED — it breaks the rules above.
# Do not use it.

## r/opensource — LATER post (flair: Promotional; only after the combined 3-tool post has aged + community contributions in between)

**Title:**
deckit — free open-source pitch deck compiler: one JSON spec in, valid .pptx out, offline, Rust + MCP

**Body:**
I built this — a free (MIT) offline pitch deck compiler in Rust. Describe a deck in one JSON spec and get a valid .pptx: title/bullets/text/table/bar-chart layouts, templates, validate-before-build, PDF preview export. MCP server with 4 tools for Claude Code / Cursor / Codex.

deckit — PowerPoint for AI Agents: Build a full pitch deck from one JSON spec. Skip fragile python-pptx scripts and manual formatting—generate a valid .pptx in one command with 2.4x fewer tokens. Offline, fast, and free. (2.4x measured on the sample deck in the repo: 359 tokens of deck spec vs 860 tokens of python-pptx script. Honest note: below the 3x target I set myself.)

One thing to be explicit about: the niche is occupied — ppt-rs, SlideForge and Presenton already build decks headlessly. deckit is not a novel feature set; it is the small-DSL + MCP + validate/rollback + offline-single-binary version of the same job, for AI agents.

Quickstart:
```
cargo install --git https://github.com/creatorops-studio/deckit
deckit build deck.json -o deck.pptx
```

Repo: https://github.com/creatorops-studio/deckit

## r/rust — weekly thread comment ONLY (no standalone post)

**Where:** the current week's stickied "What's Everyone Working on This Week?" thread in r/rust. Post as ONE short comment (do not post a separate comment per tool — the first 3 tools share one combined comment in the parent file; add deckit to that comment if it is still the same week, otherwise its own short comment).

**Comment:**
This week I also shipped deckit — PowerPoint for AI Agents: a tiny Rust CLI that builds a valid .pptx from one JSON deck spec (title/bullets/text/table/bar-chart, templates, validate-before-build), with an MCP server, offline, 2.4x fewer tokens than a python-pptx script (measured). https://github.com/creatorops-studio/deckit

**Why a comment, not a post:** r/rust Rule 7 + the 4-month rule — this tool launched 5 Dec 2026, so a standalone showcase post would fail the rules (no "Showcase" flair exists; apps are "not on-topic" unless they are libraries/tools for Rust programmers developed regularly for 4+ months with a full write-up). Revisit a standalone r/rust post after 4 months of regular development + a full write-up.
