# Decoder conformance: zstd, LZ4, xz/LZMA and brotli outside the C reference

[![DOI](https://zenodo.org/badge/DOI/10.5281/zenodo.25011720.svg)](https://doi.org/10.5281/zenodo.25011720)

Differential testing of 17 pure-Rust, pure-Go and pure-JavaScript decoders against the reference C
libraries (libzstd, liblz4, liblzma, libbrotli), plus Go's bzip2 and snappy decoders. It combines a valid-stream
corpus encoded by the reference CLIs with mutation-based differential fuzzing. Every finding below has a minimized
reproducer and was checked against the reference decoder.

**Write-up:** https://frostbyrne.github.io/decoder-conformance/

**17 confirmed findings, 13 with ready-to-apply patches** (in [`patches/`](patches/)).
None has been submitted upstream from here. Maintainers and users are welcome to take any patch; see
[How to use these results](#how-to-use-these-results).

## Findings

| id | implementation | class | severity | summary | repro | patch |
|---|---|---|---|---|---|---|
| JS1 | lz4js (JS, ~1.5M downloads/week) 0.2.0 | Wrong output | high | Frames with block checksums decode to wrong output without an error ([details](patches/lz4js-block-checksum-offset.md)) | `corpus/lz4/*._BX.lz4 (gen_corpus.sh), or the 79-byte frame in the patch's test` | [patch](patches/lz4js-block-checksum-offset.patch) |
| G2 | klauspost/compress (Go) zstd v1.20.5, master e4d2d7d | Rejects valid input | medium | Valid frames rejected when the last FSE state update of the Huffman weights reads past the start of the bitstream ([details](triage/go.md#g2-klauspost-zstd-rejects-valid-huffman-weight-fse-streams-whose-last-state-update-reads-past-the-start)) | `gofuzz/finds/zstd/huf_weights_fse_straddle_min.zst` | [patch](patches/klauspost-compress-fse-final-overread.patch) |
| N1 | lz4_flex (Rust) 0.14.2, main 5080e9a | Rejects valid input | medium | Any frame that follows a legacy frame fails with BlockTooBig ([details](triage/lz4.md)) | `triage/lz4/legacy-then-legacy.bin` | [patch](patches/lz4_flex-legacy-frame-boundaries.patch) |
| R1-R3 | lzma-rust2 (Rust, ~19M recent downloads) 0.26.0, main f4b1862 | Accepts invalid input | medium | XZ integrity fields not verified: Index records, Block Header sizes, Stream Footer Backward Size ([details](triage/xz.md)) | `triage/xz/lzma_rust2_xz_index_usize_mismatch.bin` | — |
| B2 | brotli-decompressor (Rust) 6.4.2 | API error handling | low | Read/Write wrappers report a decode error once, then look like a clean EOF ([details](triage/brotli.md)) | `triage/brotli/hello_truncated.bin` | [patch](patches/brotli-decompressor-sticky-io-errors.patch) |
| B4 | brotli.js (JS) 2.2.0 | Accepts invalid input | low | Padding bits never checked ([details](triage/brotli.md)) | `triage/brotli/empty_padding_nonzero.bin` | — |
| G3 | pierrec/lz4 (Go) v4.1.35, v4 ef1400d | Rejects valid input (**FIXED upstream** in [#332](https://github.com/pierrec/lz4/pull/332), verified at 115a936) | low | Block rejected when the last (literals-only) token has non-zero match-length bits ([details](triage/go.md)) | `gofuzz/finds/lz4/last_token_matchlen_nibble_min.lz4` | [patch](patches/pierrec-lz4-last-token-matchlen.patch) |
| L2 | lzma-rs (Rust) 0.3.0, master 1f14478 | Accepts invalid input | low | Range decoder ignores its first init byte (must be 0) ([details](triage/xz.md)) | `triage/xz/lzma_rs_rc_first_byte_nonzero.lzma.bin` | [patch](patches/lzma-rs-rangecoder-init-byte.patch) |
| L3 | lzma-rs (Rust) 0.3.0 | Accepts invalid input | low | Unknown-size .lzma accepted at EOF without an end marker (truncation accepted) ([details](triage/xz.md)) | `triage/xz/lzma_rs_no_eopm_unknown_size.lzma.bin` | [patch](patches/lzma-rs-require-end-marker.patch) |
| N2 | lz4_flex (Rust) 0.14.2, main 5080e9a | Accepts invalid input | low | Legacy block sizes parsed with modern-frame rules: size 0 silently ends the frame, high bit copies raw bytes ([details](triage/lz4.md)) | `triage/lz4/legacy-zero-blocksize.bin` | [patch](patches/lz4_flex-legacy-frame-boundaries.patch) |
| R4 | lzma-rust2 (Rust) 0.26.0 | Accepts invalid input | low | Unknown-size .lzma: end marker accepted while the range coder is unfinished ([details](triage/xz.md)) | `triage/xz/lzma_rust2_eopm_rc_not_finished.lzma.bin` | — |
| R5 | lzma-rust2 (Rust) XzReaderMt 0.26.0 | Rejects valid input | low | Multi-threaded reader rejects concatenated .xz streams ([details](triage/xz.md)) | `triage/xz/valid_two_streams.xz.bin` | — |
| Z1 | ruzstd (Rust) 0.9.1, master | Accepts invalid input | low | Frame header reserved bit never checked ([details](triage/zstd.md)) | `triage/zstd/ruzstd-fhd-reserved-bit.bin` | [patch](patches/ruzstd-fhd-reserved-bit.patch) |
| Z2 | ruzstd (Rust) 0.9.1, master 881ce5d | Accepts invalid input | low | 4-stream Huffman literals: per-stream symbol counts not enforced ([details](triage/zstd.md)) | `triage/zstd/huf4-stream-counts-shifted.bin` | [patch](patches/ruzstd-huf4-stream-symbol-counts.patch) |
| Z3 | ruzstd (Rust) 0.9.1, master | Accepts invalid input | low | Match offsets not checked against Window_Size; result depends on which API is used ([details](triage/zstd.md)) | `triage/zstd/ruzstd-offset-beyond-window.bin` | [patch](patches/ruzstd-offset-beyond-window.patch) |
| Z5 | structured-zstd (Rust) 0.4.4, main c743f3f | Accepts invalid input | low | Symbol_Compression_Modes reserved bits not checked ([details](triage/zstd.md)) | `triage/zstd/sz-seq-modes-reserved-bits.bin` | [patch](patches/structured-zstd-seq-modes-reserved-bits.patch) |
| Z6 | ruzstd (Rust) 0.9.1, master | Accepts invalid input | low | Declared Frame_Content_Size never compared with decoded size ([details](triage/zstd.md)) | `triage/zstd/ruzstd-fcs-short.bin` | [patch](patches/ruzstd-frame-content-size-check.patch) |

Already reported upstream (confirmed, not counted above):

- lz4_flex: zero-byte block treated as end of stream (PR #258), zero-size uncompressed block (#255/#258), truncation read as complete (#246/#242), legacy blocks over 8 MiB (#243)
- ulikunitz/xz: truncated .xz accepted as success (open PR #83)
- lzma-rs: backward-size overflow panic (#121/#122), no stream padding / concatenation (#66, #112)
- ruzstd: Block_Maximum_Size bypass via literals (fixed on master by PR #128, unreleased)

No bugs found (useful negative results):

- klauspost/compress zstd: no wrong output, panics or hangs in ~420k differential inputs (besides G2)
- andybalholm/brotli: zero divergences in 316k inputs
- brotli-decompressor: core decoder matches libbrotli on ~300k inputs
- ruzstd and structured-zstd: no wrong output, panics or hangs in any run, with overflow checks on
- lz4_flex: no wrong output on 60k+ valid C-encoded frames and ~11M mutations (besides the items listed)
- Go stdlib compress/bzip2, golang/snappy, klauspost snappy: no real bugs (one bug found in C libsnappy itself)

## Valid-stream conformance

Each decoder was run over every stream in the reference corpus for its format. Streams were made by the zstd 1.5.7,
lz4 1.10.0, xz 5.8.3 and brotli 1.2.0 CLIs across levels, window sizes, checksums, block sizes, dictionaries,
legacy and multi-frame layouts, and filters. A pass means byte-identical output.

| format | decoder | pass | notes |
|---|---|---|---|
| zstd | ruzstd 0.9.1 (Rust, FrameDecoder over all frames) | 522/522 | — |
| zstd | structured-zstd 0.4.4 (Rust) | 493/522 | 29× dictionary frames (no dictionary passed) |
| zstd | klauspost/compress zstd v1.20.5 (Go) | 522/522 | — |
| zstd | fzstd 0.1.1 (JS) | 519/522 | 3× dictionary frames (no dictionary passed) |
| lz4 | lz4_flex 0.14.2 (Rust) | 405/406 | 1× legacy frames |
| lz4 | pierrec/lz4 v4.1.35 (Go) | 406/406 | — |
| lz4 | lz4js 0.2.0 (JS) | 349/406 | 29× legacy frames; 28× block checksums: WRONG OUTPUT |
| xz | lzma-rust2 0.26.0 (Rust) | 319/319 | — |
| xz | lzma-rs 0.3.0 (Rust) | 235/319 | 56× BCJ/delta filters unsupported; 28× SHA-256 check unsupported |
| xz | ulikunitz/xz v0.5.18 (Go) | 263/319 | 56× BCJ/delta filters unsupported |
| lzma | lzma-rust2 0.26.0 (Rust) | 174/174 | — |
| lzma | lzma-rs 0.3.0 (Rust) | 174/174 | — |
| lzma | ulikunitz/xz/lzma v0.5.18 (Go) | 174/174 | — |
| lzma | LZMA-JS 2.3.2 (JS) | 174/174 | — |
| brotli | brotli-decompressor 6.4.2 (Rust) | 435/435 | — |
| brotli | andybalholm/brotli v1.3.0 (Go) | 435/435 | — |
| brotli | brotli.js 2.2.0 (JS) | 435/435 | — |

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
