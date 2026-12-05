#!/bin/sh
# Demo: build the sample pitch deck end to end. Run from the repo root:
#   ./demo/demo.sh
# Requires a debug or release build: cargo build (or cargo build --release)
set -e
BIN="${BIN:-./target/debug/deckit}"
if [ ! -x "$BIN" ]; then
  echo "building first..."
  cargo build --quiet
fi
cd "$(dirname "$0")/.."
echo "\$ deckit template pitch > /tmp/deck.json"
"$BIN" template pitch > /tmp/deck.json
echo
echo "\$ deckit validate /tmp/deck.json"
"$BIN" validate /tmp/deck.json
echo
echo "\$ deckit build /tmp/deck.json -o /tmp/deck.pptx"
"$BIN" build /tmp/deck.json -o /tmp/deck.pptx
echo
echo "\$ deckit pdf /tmp/deck.json -o /tmp/deck.pdf"
"$BIN" pdf /tmp/deck.json -o /tmp/deck.pdf
echo
echo "\$ deckit benchmark /tmp/deck.json | head -20"
"$BIN" benchmark /tmp/deck.json | head -20
