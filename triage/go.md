# Go decoders vs C references — in-process differential fuzz triage

Date: 2026-12-06. Harness: `gofuzz/` (cgo, one binary). Everything is local: nothing was filed, pushed or commented upstream.

## Setup

| format | Go target(s) (version) | C reference (version) |
|---|---|---|
| zstd | `klauspost/compress/zstd` v1.20.5: streaming `NewReader` + `DecodeAll` | libzstd 1.5.7 `ZSTD_decompressStream`, windowLogMax 31 |
| lz4 | `pierrec/lz4/v4` v4.1.35 frame `Reader` | liblz4 1.10.0 LZ4F, concatenated frames |
| xz | `ulikunitz/xz` v0.5.18 `NewReader` (multi-stream) | liblzma 5.8.3 `lzma_stream_decoder(LZMA_CONCATENATED)` |
| lzma | `ulikunitz/xz/lzma` v0.5.18 `NewReader` | liblzma 5.8.3 `lzma_alone_decoder` |
| brotli | `andybalholm/brotli` v1.3.0 | libbrotlidec 1.2.0 (trailing bytes = error) |
| bzip2 | Go 1.26.5 stdlib `compress/bzip2` | libbz2 1.0.8 (concatenated streams; non-`BZh` trailing bytes ignored, as the CLI does) |
| snappy (block) | `golang/snappy` v1.0.0, `klauspost/compress/snappy` v1.20.5 | libsnappy 1.2.2 `snappy_uncompress` |
| snappy (framed) | `klauspost/compress/snappy.NewReader` | `golang/snappy.NewReader` (Go-vs-Go, no C framed decoder) |

- Output is capped at 64 MiB on both sides. Hitting the cap counts as neither success nor failure.
- klauspost: `WithDecoderMaxWindow(1<<31)`, `WithDecoderConcurrency(1)`. Streaming uses `WithDecoderMaxMemory(1<<40)`; DecodeAll uses MaxMemory = 64 MiB, and its `ErrDecoderSizeExceeded` maps to the cap.
- Seeds: `corpus/<fmt>/*` under 200 KB, excluding `*.dict.zst`. bzip2 and snappy seeds were generated into `gofuzz/seeds/`.
- Seeds that a target already gets wrong when unmutated are dropped, so known valid-stream gaps don't swamp the fuzz results: 48 xz seeds (BCJ/delta filter chains are unsupported by ulikunitz) and 24 lz4 seeds (the legacy `-l` format, which LZ4F cannot read).
- Mutator and classes (mismatch / rejects_valid / accepts_invalid / panic / slow / hang, deduplicated by target + class + digit-stripped message) are ported from `fuzz/src/main.rs`. Added: a tail-byte flip mutation, a 30 s hang watchdog, and a supervisor (`run.sh`) that restarts the fuzzer after a crash or OOM and keeps the input that caused it.
- Run budget: 3 lanes at `GOMAXPROCS=1` for 45 min each.
  - zstd 25 min (~420k iterations per restart segment)
  - brotli 20 min (316k)
  - xz 20 min (137k)
  - lz4 15 min (740k)
  - bzip2 15 min (42k)
  - lzma 2 × 10 min (2 × 46k)
  - snappy 10 min (605k)
  - snappy-framed 10 min (392k)

  Logs are in `gofuzz/logs/` and raw finds in `gofuzz/raw/<fmt>/`.
- Usage:
  - `gofuzz/gofuzz fuzz <fmt> <secs> <seed> <files…>`
  - `gofuzz/gofuzz check <fmt> <file>` prints the reference and every target result.
  - `gofuzz/gofuzz min <fmt> <target> <in> <out>` is a greedy minimizer.
  - `gofuzz/lanes.sh` reruns the whole campaign.
- Helper scripts in `gofuzz/tools/`:
  - `fsehdr.py`: FSE table and Huffman-weight decoder written from RFC 8878
  - `zblocks.py`: zstd block/literals walker
  - `lz4strict.py`, `lz4blk.py`: lz4 block parsers
  - `snappyops.py`: snappy op dump

## Summary table

| id | package@version | class | root cause (file:line) | repro (path; hex) | duplicate status |
|---|---|---|---|---|---|
| G1 | ulikunitz/xz@v0.5.18 | **REAL-ACCEPTS-INVALID** (truncated .xz decodes as success, with silent data loss) | `format.go:319-336` (`readBlockHeader` returns the raw `io.EOF` from `io.CopyN`) → `reader.go:213-221` (`streamReader.Read` passes it through) → `reader.go:122-127` (`Reader.Read` treats `io.EOF` as end of stream) | `gofuzz/finds/xz/truncated_after_block1.xz` (36 B, returns 4 of 8 bytes, err=nil); `header_only.xz` = `fd377a585a0000016922de36`; `truncated_in_block_header.xz` (16 B) | **Duplicate**: open, unmerged PR ulikunitz/xz#83 "Reject truncated block headers" (2026-09-22). Bug still on master b261d48 / v0.5.18. |
| G2 | klauspost/compress@v1.20.5 (zstd → huff0 → fse) | **REAL-REJECTS-VALID** | `fse/decompress.go:338` `return br.close()` + `fse/bitreader.go:115-121` (`bitsRead > 64` → `io.ErrUnexpectedEOF`); surfaced at `huff0/decompress.go:65-68` | `gofuzz/finds/zstd/huf_weights_fse_straddle_min.zst` (24 B) = `28b52ffd20107d000002c10207e00f20504a4a29ffff0100` → libzstd & `zstd -d`: 16× `0x9f`; klauspost: `fse decompress returned: unexpected EOF` | **New**. No matching issue/PR (searched: "fse decompress returned", "huffman weights", "FSE weights", "bitsRead > 64", "unexpected EOF fse"). Same code on master e4d2d7d. |
| G3 | pierrec/lz4/v4@v4.1.35 | **REAL-REJECTS-VALID** (low severity) | `internal/lz4block/decode_go.go:63-66` (`if si == len(src) && mLen == 0 {break} else if si >= len(src) {error}`); `decode_amd64.s:601-604` ("Remaining length must be zero" → err_corrupt); same pattern in arm/arm64 asm | `gofuzz/finds/lz4/last_token_matchlen_nibble_min.lz4` (29 B) = `04224d186040820e0000004f61626364040004` **`5f`** `6461626364` `00000000` → liblz4 / `lz4 -d`: `abcd`×8; pierrec: `lz4: invalid source or destination buffer too short` | **New**. No matching issue (searched: "last sequence", "last token", "match length last", and the error string; hits #195/#198/#191/#233 are unrelated). Same check on branch v4 head ef1400d. |
| B1 | klauspost zstd | BENIGN (libzstd leniency) | Go requires every Huffman 4-stream to be consumed exactly (`huff0/decompress.go:853-856` "stream overrun 4", `huff0/bitreader.go:285-295` "stream underrun"). libzstd's fast 4X Huffman path checks only the output count, while its generic path requires `BIT_endOfDStream` | `finds/zstd/benign_huf4x_leftover_bits_1byte.zst`: 1 byte changed in the last byte of stream 2 of a treeless literal section, leaving 1 extra bit | n/a |
| B2 | klauspost zstd | BENIGN (Go stricter, per spec) | match offset larger than Window_Size: `match offset (265502) bigger than current history` | `finds/zstd/benign_offset_beyond_window.zst` (window descriptor 0x48→0x40) | n/a |
| B3 | klauspost zstd | BENIGN (Go stricter, per spec; misleading error text) | RLE block of 131073 B exceeds Block_Maximum_Size (128 KiB) → `blockdec.go:147-152` `ErrWindowSizeExceeded`. libzstd accepts. | `finds/zstd/benign_rle_block_gt_128k.zst` (50 B, `.hex` alongside) | n/a |
| B4 | klauspost zstd | BENIGN (config / doc) | empty input → `Ok(0)` (zero frames); libzstd stream API reports an unfinished frame. Also: `DecodeAll` `window size exceeded` when window > the 64 MiB MaxMemory I set. Streaming decoder reserves `windowSize + 2×block` up front (`history.go:86-96`), and the fuzzer OOM-crashed twice under `ulimit -v` because I allowed a 2 GiB window. The reservation is virtual: a 12-byte windowLog-29 frame gives TotalAlloc 512 MiB but RSS 7 MB. | `raw/zstd/crash-rc2-*.bin` | n/a |
| B5 | pierrec lz4 | BENIGN (spec permits) | block ends right after a match (no final literal-only sequence). lz4_Block_format.md says a decoder "is allowed to reject", so accepting is allowed. | `finds/lz4/benign_block_ends_with_match.lz4` | n/a |
| B6 | pierrec lz4 | BENIGN | empty input → `Ok(0)`; LZ4F needs a header | `raw/lz4/pierrec_lz4-accepts_invalid-22-904.bin` (0 B) | n/a |
| B7 | stdlib compress/bzip2 | BENIGN (documented leniency, output still CRC-checked) | incomplete Huffman table accepted via the "superfluous level" handling (`compress/bzip2/huffman.go:175-199`, comment: "this bug has been observed in the wild"). libbz2 → BZ_DATA_ERROR. Output was identical to the original and passed the block and stream CRCs. | `finds/bzip2/benign_incomplete_huffman_superfluous_level.bz2` | n/a |
| B8 | stdlib compress/bzip2 | BENIGN (Go stricter) | over-subscribed code lengths in an **unused** Huffman table → `equal symbols in Huffman tree`. libbz2 never validates unused tables. | `finds/bzip2/benign_oversubscribed_unused_tree.bz2` | n/a |
| B9 | stdlib compress/bzip2 | BENIGN (documented) | randomized blocks → `deprecated randomized files` (`bzip2.go:241-243`); no encoder since 0.9.5 emits them | `finds/bzip2/benign_randomized_block.bz2` | n/a |
| B10 | stdlib compress/bzip2 | BENIGN | trailing garbage after the last stream (`BZ…`/`B`) is rejected. The bzip2 CLI warns and ignores it ("trailing garbage after EOF ignored"), and Python `bz2.decompress` also rejects. | `finds/bzip2/benign_trailing_garbage.bz2` | n/a |
| B11 | golang/snappy, klauspost snappy | BENIGN (**C reference bug**, not Go) | literal length `0xffffffff+1` wraps to 0 in libsnappy's 32-bit arithmetic, so libsnappy accepts; both Go decoders correctly reject a literal longer than the input | `finds/snappy/benign_libsnappy_literal_len_u32_wrap.sz` (80 B, `.hex` alongside; tag `fc ffffffff` at offset 0x4b) | not checked (C lib, out of scope) |
| B12 | klauspost/compress/snappy | BENIGN (documented) | `snappy.Decode` delegates to `s2.Decode`, which accepts the S2 "repeat offset" copy (offset 0). `snappy.DecodeStrict` exists for strict decoding (`snappy/decode_strict.go:9-17`). | `finds/snappy/benign_klauspost_s2_repeat_offset0.sz` | n/a |
| B13 | ulikunitz/xz/lzma | BENIGN (implementation limit) | `.lzma` header dict size ≥ 2^31 → `header dictionary size 2147483648 exceeds configured dictionary capacity 2147483647` (`lzma.MaxDictCap`). liblzma accepts up to 2^32-1. | `finds/lzma/benign_dict_2GiB.lzma` | n/a |
| B14 | ulikunitz/xz/lzma | BENIGN (liblzma restriction; Go follows the LZMA SDK spec) | properties byte with lc+lp > 4 (e.g. `0x59` = lc8/lp4/pb1, `0x7f` = lc1/lp4/pb2). liblzma's alone decoder returns LZMA_FORMAT_ERROR because it applies the LZMA2 limit lc+lp ≤ 4. The LZMA SDK spec allows lc ≤ 8, lp ≤ 4, pb ≤ 4 independently, so Go accepting is correct. | `finds/lzma/benign_lc_plus_lp_gt4.lzma` (23 B, `.hex` alongside) | n/a |

No panics, hangs, or reproducible slow inputs were found in any Go target. The "slow" hits (4–7 s, zstd) did not reproduce on re-run; they came from machine load, which was around 16. brotli (andybalholm v1.3.0) had **zero** divergences in 316k iterations. Framed snappy (klauspost vs golang) had zero divergences in 392k iterations.

---

## G1: ulikunitz/xz accepts truncated streams (missing index/footer, missing blocks)

**Behaviour.** If an `.xz` input ends exactly at a block-header boundary or inside a block header, `xz.Reader` returns all data decoded so far, then `io.EOF`. That is a clean success. No index, footer or stream padding is ever verified. Measured truncations:

- `sz_1023._6.xz` (608 B): every truncation length 12–31, plus **584** (the end of the only block, so index and footer are missing), gives `Ok` with err=nil.
- A 3-block file cut at a block boundary returns 1000 or 2000 of 3000 bytes with no error.
- liblzma returns `LZMA_BUF_ERROR` for every one of these, and `xz -d` reports "Unexpected end of input".

The xz format requires the index and footer (Index records, Backward Size, footer CRC32). This is silent data loss on truncated downloads or files.

**Root cause.** `readBlockHeader` (`format.go:319`, `:332`) uses `io.CopyN`, which returns `io.EOF` on short input. `streamReader.Read` (`reader.go:213-221`) converts only `errIndexIndicator` and passes every other error through unchanged. The outer `Reader.Read` (`reader.go:122-127`) sees `io.EOF`, sets `r.sr = nil`, and starts the next stream. `newStreamReader` then gets a 0-byte `ReadFull` → `io.EOF` (allowed, because that is how "no more streams" is detected), and the result reaches `io.Copy` as success.

**Suggested fix.** In `streamReader.Read`, map `io.EOF` from `readBlockHeader` to `io.ErrUnexpectedEOF` (the end of a stream is signalled only by `errIndexIndicator`). Or do the same mapping inside `readBlockHeader` after the first byte has been read. Open PR #83 does the former and includes tests.

**Duplicate status.** Open PR ulikunitz/xz#83 by jeremynorris, 2026-09-22, "Reject truncated block headers", not merged. master (b261d48, 2026-11-29, v0.5.18) is still affected.

Repros: `gofuzz/finds/xz/{header_only,truncated_in_block_header,truncated_after_block1}.xz`, each with a `.hex` file. The full file they were cut from is `printf AAAABBBB | xz -0 -T1 --check=crc32 --block-size=4`.

---

## G2: klauspost zstd rejects valid Huffman-weight FSE streams whose last state update reads past the start

**Behaviour.** When a Huffman tree description uses FSE-compressed weights, the FSE bitstream ends when a state update needs more bits than remain. RFC 8878 §4.2.1.2 says: *"If updating state after decoding a symbol would require more bits than remain in the stream, it is assumed that extra bits are 0. Then, symbols for each of the final states are decoded and the process is complete."* libzstd (`FSE_decompress_wksp`: emit, `BIT_reloadDStream == overflow` → emit the other state, then stop) implements this exactly.

klauspost handles only the exact case, where all bits are consumed and the next update needs ≥1 bit (`fse/decompress.go` `finished()`). When the last update *straddles* the start (needs n bits but only k<n remain), it reads past the start. `bitReader.close()` then sees `bitsRead > 64` and returns `io.ErrUnexpectedEOF`. huff0 wraps that as `fse decompress returned: unexpected EOF`, and the whole frame is rejected.

**Evidence.**
- Fuzzer find: a 1-byte change (offset 19, `00→20`) in `corpus/zstd/bin_lowent._3___no_check.zst`. libzstd decodes all 500000 bytes; both klauspost paths reject.
- My RFC-based weight decoder (`gofuzz/tools/fsehdr.py`) shows the original stream ends on the exact boundary (last update needs 1 bit, 0 remain). The mutated stream needs 5 bits with 4 remaining. Its weights `[1,1,1,0…,1@157,0]` give a valid Huffman tree: total 4 → maxBits 3, implied last weight 3.
- Hand-built minimal frame (24 B): single-segment, FCS=16, one compressed block, 1-stream literals using that tree, 16 × the 1-bit code, 0 sequences. `zstd -d` and libzstd output 16 × `0x9f`. klauspost (asm and `-tags noasm`) rejects.
- Control: the same frame with the unmutated tree is rejected by both decoders, as it should be.

```
28b52ffd 20 10 | 7d0000 | 02c102 | 07 e00f20504a4a29 | ffff01 | 00
magic    FHD FCS  blkhdr  lit-hdr  tree(FSE weights)   stream  nbSeq=0
```

**Root cause.** `fse/decompress.go:322-338` (final loop + `return br.close()`) with `fse/bitreader.go:115-121`. The same code is used by `huff0.ReadTable`, so it affects every zstd literal section and dictionary that uses FSE-compressed Huffman weights. It also affects the standalone `fse.Decompress`, whose format is compatible with Yann Collet's FSE.

**Suggested fix.** Treat a final state update that over-reads by fewer than `tableLog` bits as termination: zero-fill, emit the other state's symbol, stop. Practically:
- in the final loop, after `s1.next()`, check `br.bitsRead > 64` → append `s2.final()` and break (symmetrically for s2);
- then return `nil` instead of `close()`'s error in that case;
- keep the error only for over-reads during the bulk loop.

This mirrors libzstd's `BIT_DStream_overflow` handling. Add the 24-byte frame as a regression test.

**Severity.** Low to medium. libzstd's encoder flushes in a way that never straddles, so this mainly affects third-party encoders and crafted streams that libzstd accepts. It is a real interoperability gap: a frame that `zstd -d` decodes, klauspost rejects.

**Duplicate status.** New. gh searches of klauspost/compress issues and PRs (state all) for "fse decompress returned", "huffman weights", "FSE weights", "unexpected EOF fse", "bitsRead > 64", "valid stream rejected", "libzstd accepts" found nothing relevant. Recent related merges are #1348 (single-symbol sequence tables) and #1354 (offset table accuracy log), both different code. master e4d2d7d (2026-12-06) has identical `bitReader.close`.

---

## G3: pierrec/lz4 rejects a final token with a non-zero match-length nibble

**Behaviour.** lz4_Block_format.md, "End of block conditions" 1: *"The last sequence contains only literals… The low 4 bits of its `token` (the `matchlength` field) are unused: encoders should set them to 0, and decoders ignore them."* liblz4 and `lz4 -d` ignore the nibble. pierrec returns `lz4: invalid source or destination buffer too short` (`lz4errors.ErrInvalidSourceShortBuffer`) for blocks whose last token has `token&0xF != 0`.

**Repro.** `gofuzz/finds/lz4/last_token_matchlen_nibble_min.lz4` (29 B) is the `lz4 -c` encoding of `abcd`×8 with the final token changed from `0x50` to `0x5f`. The frame has no content checksum, and the content would be unchanged anyway. The fuzzer's original find is `last_token_matchlen_nibble.lz4` (sz_255, token `0x50→0x51`). The Go generic path (`-tags noasm`) and the amd64 asm path both reject. `lz4.UncompressBlock` shares `decodeBlock` and is affected the same way.

**Root cause.**
- `internal/lz4block/decode_go.go:62-66`: `mLen := b & 0xF; if si == uint(len(src)) && mLen == 0 { break } else if si >= uint(len(src)) { return hasError }`
- `decode_amd64.s:601-604` (`end:` "Remaining length must be zero" `TESTQ CX, CX; JNE err_corrupt`), with equivalents in `decode_arm64.s` and `decode_arm.s`.

**Suggested fix.**
- Go: `if si == uint(len(src)) { break }` (drop the `mLen == 0` condition).
- asm: remove the `TESTQ CX, CX / JNE err_corrupt` at `end:` (and the arm equivalents), or zero CX on the "literals reached end of src" path.

**Severity.** Low: compliant encoders write 0. It is still an explicit "decoders ignore them" clause in the spec.

**Duplicate status.** New. gh searches of pierrec/lz4 issues and PRs for "last sequence", "last token", "match length last", and "invalid source or destination buffer too short" returned only #195/#198/#191/#189/#136/#51/#233, which are unrelated (32-bit, dictionaries, memmove, user errors). Branch v4 head ef1400d (2026-12-03) still has `mLen == 0` at decode_go.go:63.

---

## Notes on BENIGN calls

- **B1** (`stream overrun 4` / `stream underrun`, 3 distinct finds). I confirmed with an instrumented copy that the stream had 1 (and in another case 26) unconsumed bits after all symbols. libzstd's own single-stream/generic Huffman path rejects the same condition: the 24-byte frame with an extra pad bit (`…ffff0300`) gets "Data corruption detected". So the acceptance comes from libzstd's 4X fast path, which validates only the output count. Go agrees with libzstd's strict path.
- **B2/B3**: Go rejects streams that violate RFC 8878 (an offset larger than Window_Size; a block larger than Block_Maximum_Size). libzstd is lenient. B3's error text, "window size exceeded" for an oversized RLE block, is misleading but harmless.
- **B11** is worth knowing for the C side: libsnappy 1.2.2 accepts a 4-byte literal length of `0xffffffff`, read as length 2^32, because the +1 wraps to 0 in 32 bits. Both Go decoders are correct.
