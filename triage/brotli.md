# brotli triage — brotli-decompressor 6.4.2 (Rust) vs libbrotli (C, via brotlic 0.8.4)

Date: 2026-12-06. Target: `brotli-decompressor` 6.4.2 (the decoder used by the `brotli` crate).
Upstream main checked out at `third_party/rust-brotli-decompressor` (HEAD `e41b417 Release 6.4.2`):
the code is identical to the crates.io release for every item below, so nothing here is fixed on main.

Other implementations run on the same inputs: Go `andybalholm/brotli` (`go/dec andybalholm_brotli`),
JS `brotli.js` 2.2.0 (`js/run.js brotlijs`), Node `zlib.brotliDecompressSync` (C libbrotli, with and
without `BROTLI_DECODER_PARAM_LARGE_WINDOW`; `triage/brnode.js`), `brotli -d` CLI 1.x.

## Tools added

- `triage/brtool/` — decodes one file every way: C stream (RFC mode and large-window mode), Rust
  `BrotliDecompressStream` with `BrotliState::new` (default) and `BrotliState::new_strict`, Rust
  `Decompressor` + `read_to_end` (buffer 4096 and 1), a sequence of raw `read()` calls, and
  `DecompressorWriter` + `write_all`/`close`/`close`. `brtool fuzz <iters> <seed> <seeds…>` is a second
  differential fuzzer that hides the known large-window difference: C large-window vs Rust default,
  C RFC-mode vs Rust strict (output and bytes consumed both compared), and Rust `Read` with
  buffers 4096/1/7 vs the Rust stream API.
- `triage/brall.sh <files>` runs Go, brotli.js, Node zlib, and Node zlib with large window.
- Reproducers: `triage/brotli/*.bin`.

## Fuzzing done

- Original `dfuzz` run (`fuzz/logs/br1.log`): 1 distinct finding, `brotli_decompressor-accepts_invalid-51-15461.bin`
  (= item B1 below). Its dedup key folds every large-window input into one finding, so this one
  class could hide others; the second campaign was built to rule that out.
- `brtool fuzz`, 2 processes × 25 min, seeds = the 253 `corpus/brotli/*.br` files under 40 KB,
  mutators include tail-byte flips (padding / ISLAST) and appending other streams. Seeds 101 and 202 each finished between 50k and 100k iterations (stopped by `timeout 1500`; logs in `triage/brlogs/`), so roughly 100k-200k inputs in total. **Zero differences of any kind**: no panics, no slow inputs, no output mismatches, no accept/reject differences in large-window or strict mode, no differences in bytes consumed against C, and no inconsistency between `Read` (buffers 4096/1/7) and the stream API. Apart from the deliberate large-window default, the Rust core decoder matches libbrotli.

## Summary table

| id | impl(s) | class | root cause | repro (hex) | duplicate? | fixed on main? |
|---|---|---|---|---|---|---|
| B1 | brotli-decompressor (all APIs: `Decompressor`, `DecompressorWriter`, `BrotliDecompressStream` with `BrotliState::new`, `brotli::BrotliDecompress`, C one-shot FFI) | REAL-ACCEPTS-INVALID by default (RFC 7932 §9.1: WBITS `0010001` is invalid). Deliberate: the decoder implements the "Large Window Brotli" extension and enables it by default. | `src/state.rs:534,544` (`new` / `new_with_custom_dictionary` set `large_window = true`); `src/decode.rs:175` takes the large-window branch | `lw_empty_min.bin` = `11 d7` (large-window marker, WBITS=23, ISLAST+ISLASTEMPTY). Fuzzer original: `11 d7 31 f0 a5 47` | Known and partly documented: README "C one-shot decoders … accept Large Window Brotli streams" (PR #99 added the opt-out for one-shot). `BrotliState::new_strict` and `set_parameter(BROTLI_DECODER_PARAM_LARGE_WINDOW, 0)` exist (PR #50). The Rust `Decompressor` docs do not say this. No issue filed about the Rust API default. | No (by design) |
| B2 | brotli-decompressor `Decompressor` (Read) and `DecompressorWriter` | REAL (API robustness, low): errors are reported only once. After the first `Err`, every later `read()` returns `Ok(0)` (a normal EOF), and `close()` returns `Ok(())`. | `src/reader.rs:417,433,438` and `src/writer.rs:347,352,453`: `self.error_if_invalid_data.take().map(Err).unwrap_or(Ok(0))`. The one stored `io::Error` is moved out on first use. | `hello_truncated.bin` = `8f 02 80 68 65 6c`: `read` gives `Ok(3), Err(InvalidData), Ok(0), Ok(0)…`. Writer: `write_all` → `Err`, then `close()` → `Ok(())` (`empty_padding_nonzero.bin` = `0e`). | Related: rbd#13 (the panic on the second `take().unwrap()` was "fixed" by changing it to `unwrap_or(Ok(0))`, which created this). Not reported as its own issue. | No |
| B3 | brotli-decompressor `Decompressor` | BENIGN / documented. `read_to_end` ignores trailing bytes after the last meta-block; an error comes only from an *extra* `read()` after the first `Ok(0)`, and only if the junk is already in the internal buffer. | `src/reader.rs:427-436` (`done` flag: the first `Ok(0)` is always returned) | `hello_trailing.bin` (rust-brotli#83 vector): `read_to_end` = `Ok("hello\n")`; `lw_empty_trailing.bin` | Duplicate: rust-brotli#83, rbd#26, rbd#28; README 2.4.0 notes. C stream API, brotlic `DecompressorReader`, Node zlib and brotli.js also accept. Go (`excessive input`) and the `brotli` CLI (`corrupt input`) reject. RFC 7932 says nothing about bytes after the stream. | n/a |
| B4 | brotli.js 2.2.0 (secondary, JS) | REAL-ACCEPTS-INVALID: never checks padding bits. It ignores PADDING_2 after the last meta-block, ignores the result of `JumpToByteBoundary` before metadata, and skips without checking before an uncompressed block (PADDING_1). | `node_modules/brotli/dec/decode.js:559-563` (the result is returned but never checked at `:686`); `:700` (`bit_pos_` rounded up without a check); no end-of-stream check after the `while (!input_end)` loop (`:639`) | `empty_padding_nonzero.bin` = `0e`. C/Go/Rust/Node: `PADDING_2`; brotli.js: OK, 0 bytes | No issue found in foliojs/brotli.js (repo is mostly unmaintained) | No |

Large-window *handling* (not acceptance) is correct. A real 19 MB large-window stream
(`brotli -q9 --large_window=25`, back-references more than 16 MiB long) decodes byte-identically in
Rust default, Rust `Read`, and C/Node in large-window mode. Rust strict rejects it with `WINDOW_BITS`,
like C in RFC mode. Go, brotli.js and Node default reject it (`WINDOW_BITS` / "Invalid reserved bit").
Note that the reference `brotli -d` CLI also turns large window on by default (`11 d7` decodes
without error).

The suspected "silent truncation" is **not** present in the normal `read_to_end` path. For the fuzzer
input the low-level `BrotliDecompressStream` returns *Success*, not an error. The Rust decoder reads
the stream as a large-window stream (WBITS=23, then ISLAST+ISLASTEMPTY), which is exactly what C does
with `BROTLI_DECODER_PARAM_LARGE_WINDOW=1` (`Success consumed=2/6 out=0`). The `Ok(0 bytes)` is
therefore B1 (followed by the 4 trailing bytes ignored as in B3), not an error being swallowed. For
truncated and corrupt inputs the first `read()` that reaches the problem does return
`Err(InvalidData)`, and `read_to_end` passes it on. The only way to get silent truncation is B2: a
caller that calls `read` again after an error.

## Cross-implementation matrix (crafted repros, `triage/brotli/`)

| file | C (RFC) | C large-win / Node lw | Rust default (stream / Read) | Rust strict | Go | brotli.js | Node zlib |
|---|---|---|---|---|---|---|---|
| `lw_empty_min.bin` `11d7` | WINDOW_BITS | OK 0 B | OK 0 B / Ok(0) | WINDOW_BITS | WINDOW_BITS | Err (reserved bit) | WINDOW_BITS |
| `lw_empty_trailing.bin` `11d731f0a547` | WINDOW_BITS | OK 0 B (consumed 2/6) | OK 0 B / Ok(0) | WINDOW_BITS | WINDOW_BITS | Err | WINDOW_BITS |
| `empty_padding_nonzero.bin` `0e` | PADDING_2 | PADDING_2 | PADDING_2 / Err | PADDING_2 | PADDING_2 | **OK 0 B** | PADDING_2 |
| `empty_trailing_byte.bin` `06ff` | OK (consumed 1/2) | OK | OK / Ok(0) | OK | excessive input | OK | OK |
| `hello_trailing.bin` | OK "hello\n" (10/18) | OK | OK / Ok(6) | OK | excessive input | OK | OK |
| `hello_truncated.bin` `8f028068656c` | NeedsMoreInput | NeedsMoreInput | NeedsMoreInput / Err after 3 B | same | unexpected EOF | Err | Z_BUF_ERROR |
| `valid_empty.bin` `06` | OK | OK | OK | OK | OK | OK | OK |

## Details

### B1 — the Rust decoder accepts Large-Window Brotli (non-RFC) streams by default

RFC 7932 §9.1: "the 7-bit value 0010001 is invalid" ... `DecodeWindowBits` (`src/decode.rs:157-191`) treats
it as the large-window marker whenever `s.large_window` is set. `BrotliState::new` and
`new_with_custom_dictionary` (`src/state.rs:534,544`) set it, and `Decompressor::new`,
`DecompressorWriter::new` and `brotli::BrotliDecompress` all build their state with those constructors.
Effect: a stream that every RFC decoder (libbrotli default, Go, Node, browsers) rejects is decoded by
Rust, with a window of up to 1 GiB (WBITS up to 30), so a server that checks streams with Rust accepts
content that clients can't decode. It also means 1 GiB windows are possible on paths where callers
expect at most 16 MiB of history (a memory/DoS consideration, although the ring buffer grows lazily).
The reference CLI does the same, and upstream chose this on purpose, so this is a documentation and
default-choice issue rather than a decoding bug.

Suggested fix: document in the `Decompressor`/`DecompressorWriter` rustdoc that large-window streams
are accepted, and show the opt-out (`set_parameter(BrotliDecoderParameter::BROTLI_DECODER_PARAM_LARGE_WINDOW, 0)`
before the first read). Better, add `Decompressor::new_strict` (or make RFC mode the default in a major
version, matching `BrotliDecoderCreateInstance`).

### B2 — errors are not sticky in the Read/Write wrappers (silent EOF after the first error)

```rust
// src/reader.rs:438 (same pattern at :417, :433; writer.rs:347, :352, :453)
BrotliResult::ResultFailure => return self.error_if_invalid_data.take().map(|e| Err(e)).unwrap_or(Ok(0)),
```
`error_if_invalid_data: Option<io::Error>` is moved out the first time it is reported. Every later
call returns `Ok(0)` for `read` (looks like a clean end of stream) or `Ok(())` for `close`. Observed:
truncated input → `Ok(3), Err(InvalidData), Ok(0), Ok(0), …`. Corrupt input → `Err, Ok(0), …`.
Writer: `write_all` → `Err`, then `close()` → `Ok(())`. Code that tolerates or retries an error
(retry loops, adapters that map `InvalidData` to a log line and keep reading, async compat layers
that poll again, or the Suricata pattern from rbd#13) sees a short, apparently complete stream. `std`
`read_to_end`/`io::copy` stop at the first `Err`, so they are not affected.

Suggested fix: keep an error state. Add a `poisoned: Option<ErrorKind>` (or keep the decoder's
`BrotliResult::ResultFailure`) and on every later call return a new
`io::Error::new(ErrorKind::InvalidData, "Invalid Data")` instead of `Ok(0)`. The same applies to
`DecompressorWriter::close`/`flush`. `ErrType` is generic in `DecompressorCustomIo`, so either require
`ErrType: Clone` or store a constructor `fn() -> ErrType`.

### B4 — brotli.js never checks padding bits (secondary implementation)

RFC 7932 §9.2 and §9.3 require the fill bits before metadata and uncompressed data, and after the last
meta-block, to be zero. brotli.js checks none of them, so `0e` decodes to an empty output. The library is
mostly unmaintained (last release 2.2.0). Fix: `if (!JumpToByteBoundary(br)) throw new Error('padding')`
at the metadata, uncompressed and end-of-stream points.
