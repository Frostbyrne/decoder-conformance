#!/bin/bash
# Build the sanitized public tree (sources, reports, repros, patches) in $1 (default ../decoder-conformance-public).
# Regenerable data (inputs/, corpus/), third-party checkouts, build outputs and local notes are excluded.
set -eu
SRC="$(cd "$(dirname "$0")/.." && pwd)"
DST="${1:-$SRC/../decoder-conformance-public}"
mkdir -p "$DST"
cd "$SRC"
rsync -a --prune-empty-dirs \
  --exclude 'target/' --exclude 'node_modules/' --exclude '__pycache__/' --exclude '.cargo/' \
  --exclude 'logs/' --exclude 'gofuzz/gofuzz' --exclude 'gofuzz/gofuzz.min' --exclude 'go/dec' \
  --include '/driver.py' --include '/gen_inputs.py' --include '/gen_corpus.sh' --include '/fetch_third_party.sh' \
  --include '/impls_extra.txt' --include '/dict.zstd' \
  --include '/tools/' --include '/tools/export_public.sh' \
  --include '/rs/' --include '/rs/Cargo.toml' --include '/rs/Cargo.lock' --include '/rs/src/***' \
  --include '/go/' --include '/go/main.go' --include '/go/go.mod' --include '/go/go.sum' \
  --include '/js/' --include '/js/run.js' --include '/js/package.json' --include '/js/package-lock.json' \
  --include '/fuzz/' --include '/fuzz/Cargo.toml' --include '/fuzz/Cargo.lock' --include '/fuzz/src/***' --include '/fuzz/finds/***' \
  --include '/gofuzz/' --include '/gofuzz/*.go' --include '/gofuzz/go.mod' --include '/gofuzz/go.sum' --include '/gofuzz/*.sh' \
  --include '/gofuzz/tools/***' --include '/gofuzz/genseeds/***' --include '/gofuzz/finds/***' \
  --include '/triage/' --include '/triage/*.md' --include '/triage/*.sh' --include '/triage/*.js' \
  --include '/triage/tools/***' --include '/triage/zstd/***' --include '/triage/lz4/***' --include '/triage/xz/***' --include '/triage/brotli/***' \
  --include '/triage/*/' --include '/triage/*/Cargo.toml' --include '/triage/*/Cargo.lock' --include '/triage/*/src/***' \
  --include '/patches/***' --include '/results/' --include '/results/*.json' --include '/results/*.txt' \
  --include '/docs/***' --include '/findings.json' --include '/tools/build_site.py' --include '/.github/***' --include '/README.md' --include '/LICENSE*' --include '/CITATION.cff' --include '/OUTREACH.md' --include '/.gitignore' \
  --exclude '*' \
  ./ "$DST/"
# Sanitize local absolute paths in text files.
grep -rIl -e '/home/' -e '/tmp/claude' "$DST" --exclude-dir=.git 2>/dev/null | while read -r f; do
  sed -i -e "s#$SRC/##g" -e "s#$SRC#.#g" -e 's#/home/[A-Za-z0-9_-]*/#~/#g' -e 's#/tmp/claude-[0-9]*/[^ )`"]*#<scratch>#g' "$f"
done
echo "exported to $DST ($(du -sh "$DST" | cut -f1))"
