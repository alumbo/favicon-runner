#!/bin/sh
# Cache busting for GitHub Pages, which lets browsers keep files ~10 minutes:
# every deploy gives the scripts and the wasm a new URL (?v=<commit>), so a
# fresh page never runs with a stale script. Run on the deployed copy only.
set -eu
v="${1:?usage: stamp.sh <version>}"
cd "$(dirname "$0")/../web"
sed -i "s|src=\"main.js\"|src=\"main.js?v=$v\"|" index.html
sed -i "s|'./replay.js'|'./replay.js?v=$v'|; s|'./story.js'|'./story.js?v=$v'|; s|'favicon_run.wasm'|'favicon_run.wasm?v=$v'|" main.js
sed -i "s|'./replay.js'|'./replay.js?v=$v'|" story.js
grep -q "main.js?v=$v" index.html && grep -q "replay.js?v=$v" main.js && grep -q "story.js?v=$v" main.js \
  && grep -q "favicon_run.wasm?v=$v" main.js && grep -q "replay.js?v=$v" story.js
