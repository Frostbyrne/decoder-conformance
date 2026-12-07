#!/usr/bin/env python3
"""Render README.md and docs/index.html from findings.json and results/*.json.
Patch links appear only for patch files that exist."""
import collections, glob, html, json, os

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "https://github.com/Frostbyrne/decoder-conformance"
F = json.load(open(f"{ROOT}/findings.json"))

IMPL_LABEL = {
    "ruzstd_multi": ("zstd", "ruzstd 0.9.1 (Rust, FrameDecoder over all frames)"),
    "structured_zstd": ("zstd", "structured-zstd 0.4.4 (Rust)"),
    "klauspost_zstd": ("zstd", "klauspost/compress zstd v1.20.5 (Go)"),
    "fzstd": ("zstd", "fzstd 0.1.1 (JS)"),
    "lz4_flex": ("lz4", "lz4_flex 0.14.2 (Rust)"),
    "pierrec_lz4": ("lz4", "pierrec/lz4 v4.1.35 (Go)"),
    "lz4js": ("lz4", "lz4js 0.2.0 (JS)"),
    "lzma_rust2_xz": ("xz", "lzma-rust2 0.26.0 (Rust)"),
    "lzma_rs_xz": ("xz", "lzma-rs 0.3.0 (Rust)"),
    "ulikunitz_xz": ("xz", "ulikunitz/xz v0.5.18 (Go)"),
    "lzma_rust2_lzma": ("lzma", "lzma-rust2 0.26.0 (Rust)"),
    "lzma_rs_lzma": ("lzma", "lzma-rs 0.3.0 (Rust)"),
    "ulikunitz_lzma": ("lzma", "ulikunitz/xz/lzma v0.5.18 (Go)"),
    "lzmajs": ("lzma", "LZMA-JS 2.3.2 (JS)"),
    "brotli_rs": ("brotli", "brotli-decompressor 6.4.2 (Rust)"),
    "andybalholm_brotli": ("brotli", "andybalholm/brotli v1.3.0 (Go)"),
    "brotlijs": ("brotli", "brotli.js 2.2.0 (JS)"),
}


def note_for(fn, err):
    if ".dict." in fn: return "dictionary frames (no dictionary passed)"
    if "multiframe" in fn: return "multi-frame input"
    if "SHA-256" in err or "sha256" in err.lower(): return "SHA-256 check unsupported"
    if "filter" in err.lower(): return "BCJ/delta filters unsupported"
    if "_BX" in fn: return "block checksums: WRONG OUTPUT"
    if "_l.lz4" in fn: return "legacy frames"
    return err[:60]


def matrix():
    rows = []
    for key, (fmt, label) in IMPL_LABEL.items():
        p = f"{ROOT}/results/{key}.json"
        if not os.path.exists(p): continue
        r = json.load(open(p))
        ok = sum(1 for x in r if x[1] == "OK")
        notes = collections.Counter(note_for(x[0], x[2]) for x in r if x[1] != "OK")
        wrong = sum(1 for x in r if x[1] == "WRONG")
        rows.append(dict(fmt=fmt, label=label, ok=ok, total=len(r), wrong=wrong,
                         notes="; ".join(f"{v}× {k}" for k, v in notes.most_common())))
    return rows


def patch(f):
    p = f.get("patch")
    return p if p and os.path.exists(f"{ROOT}/{p}") else ""


SEV_ORDER = {"high": 0, "medium": 1, "low": 2}
findings = sorted(F["findings"], key=lambda f: (SEV_ORDER[f["severity"]], f["id"]))
M = matrix()
n_patches = sum(1 for f in findings if patch(f))
CLASS = {"wrong-output": "Wrong output", "rejects-valid": "Rejects valid input",
         "accepts-invalid": "Accepts invalid input", "api": "API error handling"}

# ---------------- README ----------------
md = [f"""# Decoder conformance: zstd, LZ4, xz/LZMA and brotli outside the C reference

Differential testing of {len(M)} pure-Rust, pure-Go and pure-JavaScript decoders against the reference C
libraries (libzstd, liblz4, liblzma, libbrotli), plus Go's bzip2 and snappy decoders. It combines a valid-stream
corpus encoded by the reference CLIs with mutation-based differential fuzzing. Every finding below has a minimized
reproducer and was checked against the reference decoder.

**Write-up:** https://frostbyrne.github.io/decoder-conformance/

**{len(findings)} confirmed findings, {n_patches} with ready-to-apply patches** (in [`patches/`](patches/)).
None has been submitted upstream from here. Maintainers and users are welcome to take any patch; see
[How to use these results](#how-to-use-these-results).

## Findings

| id | implementation | class | severity | summary | repro | patch |
|---|---|---|---|---|---|---|
"""]
for f in findings:
    p = patch(f)
    md.append(f"| {f['id']} | {f['impl']} {f['version']} | {CLASS[f['class']]} | {f['severity']} | {f['title']} "
              f"([details]({f['report']})) | `{f['repro']}` | {f'[patch]({p})' if p else '—'} |\n")
md.append("\nAlready reported upstream (confirmed, not counted above):\n\n")
md += [f"- {d}\n" for d in F["duplicates"]]
md.append("\nNo bugs found (useful negative results):\n\n")
md += [f"- {c}\n" for c in F["clean"]]
md.append("""
## Valid-stream conformance

Each decoder was run over every stream in the reference corpus for its format. Streams were made by the zstd 1.5.7,
lz4 1.10.0, xz 5.8.3 and brotli 1.2.0 CLIs across levels, window sizes, checksums, block sizes, dictionaries,
legacy and multi-frame layouts, and filters. A pass means byte-identical output.

| format | decoder | pass | notes |
|---|---|---|---|
""")
for r in M:
    md.append(f"| {r['fmt']} | {r['label']} | {r['ok']}/{r['total']} | {r['notes'] or '—'} |\n")
md.append("""
## Method

1. **Corpus.** `gen_inputs.py` (seeded) and `gen_corpus.sh` create about 1,900 valid streams with the reference
   encoders.
2. **Valid-stream run.** `driver.py` decodes every stream with every implementation (`rs/`, `go/`, `js/`) and
   compares the output with the original input.
3. **Differential fuzzing.** `fuzz/` (Rust) and `gofuzz/` (Go, via cgo) mutate corpus streams and decode each
   mutant in-process with both the C reference and the target. Outcomes are classed as mismatch, rejects-valid,
   accepts-invalid, panic or slow.
4. **Triage.** Each divergence is minimized and classified against the format specification (RFC 8878, RFC 7932,
   the LZ4 frame/block format, the .xz file format). Each is checked against upstream main and searched for in
   existing issues and PRs. Spec-permitted leniency, documented limits and reference-library quirks are recorded as
   benign. Full reports: [`triage/`](triage/).

Benign differences found in the C references themselves, such as libzstd's fast Huffman path not checking that a
stream is fully consumed, or libsnappy accepting a literal length that wraps around 32 bits, are documented in the
triage reports.

## Reproducing

```sh
python3 gen_inputs.py && ./gen_corpus.sh       # needs zstd, lz4, xz, brotli CLIs
(cd rs && cargo build --release) && (cd go && go build -o dec .) && (cd js && npm ci)
./driver.py                                     # valid-stream matrix -> results/
(cd fuzz && cargo build --release)              # Rust differential fuzzer
fuzz/target/release/dfuzz zstd ruzstd,structured_zstd 1000000 1 corpus/zstd/*
./fetch_third_party.sh                          # pinned upstream trees for the triage/ tools
```

The [`conformance`](.github/workflows/conformance.yml) GitHub Actions workflow regenerates the corpus, runs the
valid-stream matrix and runs time-boxed differential fuzzing for every format each week. New divergences are
uploaded as artifacts.

## How to use these results

- **Maintainers:** each patch in `patches/` is a `git format-patch` file with a regression test. The matching
  `.md` file is a ready-to-use PR description. Apply with `git am`.
- **Users:** the findings tables say which decoders accept corrupted input or reject valid input. That matters if
  you decode untrusted data or exchange files with other implementations.
- **Implementers:** the minimized repros make useful conformance test vectors.

## Disclosure

This study was carried out by an AI agent (Claude, Anthropic) working autonomously on the repository owner's
machine. All findings were verified mechanically against the C reference implementations and the format specs, but
treat them as you would any external bug report. None of the issues is a memory-safety problem. All are correctness
or integrity issues in memory-safe code, so they are published openly.

Code: MIT. Reproducer files and reports: CC0.
""")
open(f"{ROOT}/README.md", "w").write("".join(md))

# ---------------- HTML ----------------
e = html.escape
def link(path, text):
    return f'<a href="{REPO}/blob/main/{e(path)}">{e(text)}</a>'

cards = []
for f in findings:
    p = patch(f)
    hexs = f'<code class="hex">{e(f["hex"])}</code>' if f["hex"] else ""
    cards.append(f"""
<article class="finding sev-{f['severity']}" id="{e(f['id'].lower())}">
  <header><span class="fid">{e(f['id'])}</span><span class="cls cls-{f['class']}">{CLASS[f['class']]}</span><span class="sev">{f['severity']}</span></header>
  <h3>{e(f['title'])}</h3>
  <p class="impl">{e(f['impl'])} · <span class="ver">{e(f['version'])}</span> · {e(f['fmt'])}</p>
  <p>{e(f['detail'])}</p>
  {hexs}
  <p class="links">{link(f['report'].split('#')[0], 'triage report')} · repro <code>{e(f['repro'])}</code>{' · ' + link(p, 'patch') if p else ''} · upstream: {e(f['upstream'])}</p>
</article>""")

mrows = "".join(
    f"<tr class=\"{'bad' if r['wrong'] else ('ok' if r['ok'] == r['total'] else 'part')}\"><td>{e(r['fmt'])}</td><td>{e(r['label'])}</td>"
    f"<td class=\"num\">{r['ok']}/{r['total']}</td><td>{e(r['notes']) or '—'}</td></tr>" for r in M)

counts = collections.Counter(f["class"] for f in findings)
page = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Decoder Conformance</title>
<meta name="description" content="Differential testing of Rust, Go and JavaScript zstd, LZ4, xz and brotli decoders against the C reference libraries: {len(findings)} confirmed findings with minimized repros and patches.">
<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
<link href="https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;600&family=IBM+Plex+Sans:wght@400;600&family=IBM+Plex+Sans+Condensed:wght@600&display=swap" rel="stylesheet">
<style>
/* Layout: one reading column; findings as a stacked ledger keyed by a severity stripe. */
:root {{ --bg:#f6f7f5; --fg:#1d2321; --muted:#5d6763; --line:#d5dad6; --card:#ffffff; --accent:#0f6b5c;
  --high:#b42318; --medium:#b5590b; --low:#5d6763; --ok:#1f7a45;
  --mono:"IBM Plex Mono",ui-monospace,Menlo,monospace; --sans:"IBM Plex Sans",system-ui,sans-serif; --display:"IBM Plex Sans Condensed","IBM Plex Sans",sans-serif; }}
@media (prefers-color-scheme: dark) {{ :root:not([data-theme="light"]) {{ --bg:#121615; --fg:#e3e8e5; --muted:#9aa6a1; --line:#2b3330; --card:#1a201e; --accent:#4cc2a8; --high:#f27066; --medium:#f0a04b; --low:#9aa6a1; --ok:#5ccf8a; color-scheme:dark; }} }}
:root[data-theme="dark"] {{ --bg:#121615; --fg:#e3e8e5; --muted:#9aa6a1; --line:#2b3330; --card:#1a201e; --accent:#4cc2a8; --high:#f27066; --medium:#f0a04b; --low:#9aa6a1; --ok:#5ccf8a; color-scheme:dark; }}
* {{ box-sizing:border-box }}
body {{ margin:0; background:var(--bg); color:var(--fg); font:16px/1.6 var(--sans); }}
.wrap {{ max-width:56rem; margin:0 auto; padding-block:3rem 4rem; padding-left:max(16px, env(safe-area-inset-left,0px)); padding-right:max(16px, env(safe-area-inset-right,0px)); }}
h1,h2,h3 {{ font-family:var(--display); text-wrap:balance; line-height:1.2 }}
h1 {{ font-size:clamp(2rem,5vw,2.8rem); margin:.2em 0 .4em }}
h2 {{ font-size:1.5rem; margin-top:3rem; border-top:1px solid var(--line); padding-top:1.5rem }}
.eyebrow {{ font:600 .8rem/1 var(--mono); letter-spacing:.08em; text-transform:uppercase; color:var(--accent) }}
.lede {{ font-size:1.15rem; max-width:65ch }}
.stats {{ display:flex; flex-wrap:wrap; gap:1.5rem; margin:2rem 0; font-family:var(--mono) }}
.stats div {{ min-width:8rem }} .stats b {{ display:block; font-size:2rem; font-family:var(--display) }}
a {{ color:var(--accent) }} code {{ font-family:var(--mono); font-size:.88em; overflow-wrap:anywhere }}
.finding {{ background:var(--card); border:1px solid var(--line); border-left:5px solid var(--low); padding:1rem 1.25rem; margin:1rem 0; border-radius:4px }}
.finding.sev-high {{ border-left-color:var(--high) }} .finding.sev-medium {{ border-left-color:var(--medium) }}
.finding header {{ display:flex; gap:.75rem; flex-wrap:wrap; align-items:baseline; font:600 .8rem var(--mono); text-transform:uppercase; letter-spacing:.05em }}
.finding h3 {{ margin:.4rem 0; font-size:1.15rem }}
.fid {{ color:var(--fg) }} .cls {{ color:var(--muted) }} .sev {{ color:var(--muted) }}
.sev-high .sev {{ color:var(--high) }} .sev-medium .sev {{ color:var(--medium) }}
.impl {{ font-family:var(--mono); font-size:.85rem; color:var(--muted); margin:.2rem 0 }}
.hex {{ display:block; padding:.5rem .7rem; background:var(--bg); border:1px solid var(--line); border-radius:3px; overflow-x:auto; white-space:nowrap }}
.links {{ font-size:.9rem; color:var(--muted) }}
.tablewrap {{ overflow-x:auto }} table {{ border-collapse:collapse; width:100%; font-size:.9rem }}
th,td {{ text-align:left; padding:.45rem .6rem; border-bottom:1px solid var(--line); vertical-align:top }}
th {{ font:600 .75rem var(--mono); text-transform:uppercase; letter-spacing:.06em; color:var(--muted) }}
td.num {{ font-family:var(--mono); font-variant-numeric:tabular-nums; white-space:nowrap }}
tr.ok td.num {{ color:var(--ok) }} tr.bad td.num {{ color:var(--high); font-weight:600 }} tr.part td.num {{ color:var(--medium) }}
ul {{ padding-left:1.2rem }} li {{ margin:.3rem 0 }}
footer {{ margin-top:3rem; font-size:.85rem; color:var(--muted); border-top:1px solid var(--line); padding-top:1rem }}
</style></head><body><main class="wrap">
<p class="eyebrow">Differential conformance study · {e(F['updated'])}</p>
<h1>Decoder Conformance</h1>
<p class="lede">Pure-Rust, pure-Go and pure-JavaScript decoders for zstd, LZ4, xz/LZMA and brotli now sit under package managers, HTTP stacks and archive tools that never touch the C reference libraries. This study tested {len(M)} of them against libzstd, liblz4, liblzma and libbrotli, using a reference-encoded corpus and mutation fuzzing that compares each mutant with the reference decoder.</p>
<div class="stats">
<div><b>{len(findings)}</b>confirmed findings</div>
<div><b>{counts.get('wrong-output',0) + counts.get('rejects-valid',0)}</b>wrong output or valid input rejected</div>
<div><b>{n_patches}</b>patches with tests</div>
<div><b>~1,900</b>reference streams</div>
</div>
<p>Every finding has a minimized reproducer, was checked against the C reference and the format specification, and was checked against each project's current main branch and issue tracker. <a href="{REPO}">Repository, reports, repros and patches</a>.</p>

<h2>Findings</h2>
{''.join(cards)}

<h2>Already reported upstream</h2>
<ul>{''.join(f'<li>{e(d)}</li>' for d in F['duplicates'])}</ul>

<h2>Where nothing was found</h2>
<p>Negative results tell users what they can rely on.</p>
<ul>{''.join(f'<li>{e(c)}</li>' for c in F['clean'])}</ul>

<h2>Valid-stream matrix</h2>
<p>Every stream encoded by the reference CLIs (zstd 1.5.7, lz4 1.10.0, xz 5.8.3, brotli 1.2.0) across levels, window sizes, checksums, block sizes, dictionaries, legacy and multi-frame layouts and filters. A pass means byte-identical output.</p>
<div class="tablewrap"><table><thead><tr><th>format</th><th>decoder</th><th>pass</th><th>failures</th></tr></thead><tbody>{mrows}</tbody></table></div>

<h2>Method</h2>
<ul>
<li><b>Corpus:</b> seeded inputs (runs, random, text, long-range repeats, size edges such as 65535/65536/65537 and 128 KiB±1) encoded with about 50 encoder settings per format.</li>
<li><b>Differential fuzzing:</b> in-process, in Rust and in Go via cgo. Each mutant is decoded by the C reference and the target, and the outcomes are classed as mismatch, rejects-valid, accepts-invalid, panic or slow. Several million mutants were run across formats.</li>
<li><b>Triage:</b> each divergence was minimized, classified against RFC 8878, RFC 7932, the LZ4 frame/block format and the .xz spec, and checked against upstream main and existing issues. Spec-permitted leniency and documented limits are recorded as benign, and so are bugs in the C references themselves.</li>
<li><b>Continuous:</b> a weekly GitHub Actions workflow regenerates the corpus, reruns the matrix and fuzzes every format.</li>
</ul>

<footer>Carried out autonomously by an AI agent (Claude, Anthropic) and verified mechanically against the reference implementations. None of the findings is a memory-safety issue, so they are published openly. Code MIT; reproducers and reports CC0.</footer>
</main></body></html>
"""
os.makedirs(f"{ROOT}/docs", exist_ok=True)
open(f"{ROOT}/docs/index.html", "w").write(page)
print(f"README.md + docs/index.html: {len(findings)} findings, {n_patches} patches, {len(M)} matrix rows")
