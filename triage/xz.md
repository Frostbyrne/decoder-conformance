# XZ / LZMA-alone differential-fuzz triage

Targets: **lzma-rs 0.3.0** (crates.io) and **lzma-rust2 0.26.0** (crates.io), both re-tested on GitHub `main`
(`third_party/lzma-rs` @ `1f14478` — 0.3.0 + CI/formatting commits only; `third_party/lzma-rust2` @ `f4b1862` —
0.26.0 + one encoder-only commit). Reference: liblzma via `liblzma` 0.4.9 (`XzDecoder::new_multi_decoder` for .xz,
`Stream::new_lzma_decoder` for .lzma), plus the `xz` 5.x CLI for spot checks.

Every result below reproduces identically on the release and on `main` of both crates ("fixed on main?" = **no** for all).

Re-test harness: `triage/xzrepro` (`target/release/xzrepro <decoders,comma> <files...>`; decoders `ref_xz ref_lzma
rs_rel_xz rs_main_xz rs_rel_lzma rs_main_lzma r2_rel_xz r2_main_xz r2_main_xzstream xz_mt r2_rel_lzma r2_main_lzma
r2_main_lzmastream r2_main_lzma_strict r2_index_usize`). Crafted .xz cases regenerate with `triage/xz/mkcases.py`.
Hex dumps of every repro are in `triage/xz/hexdumps.txt`.

Build note: the fuzzer and `xzrepro` build with `overflow-checks` + `debug-assertions`. Only one finding (L1) depends on
that; it is called out.

## Summary table

| id | target | class | root cause (source file:line, 0.3.0 / 0.26.0 — same lines on main unless noted) | repro | duplicate? | fixed on main? |
|---|---|---|---|---|---|---|
| **R1** | lzma-rust2 `XzReader` | **REAL-ACCEPTS-INVALID** | Index records are counted but their Unpadded Size / Uncompressed Size are never compared with the decoded blocks: `src/xz/reader.rs:386-397` (`parse_index(.., \|_\| {count += 1})`) | `triage/xz/lzma_rust2_xz_index_usize_mismatch.bin`, `..._index_unpadded_mismatch.bin` | **new** (none found) | no |
| **R2** | lzma-rust2 `XzReader`, `XzStream`, `XzReaderMt` | **REAL-ACCEPTS-INVALID** | Block Header Compressed Size / Uncompressed Size parsed (`src/xz.rs:219-236`) but never checked against the actual block. XzReader drops them; XzStream discards them (`src/xz/reader.rs:1150` `let (filters, properties, _) = ...`) | `triage/xz/lzma_rust2_xz_hdr_csize_mismatch.bin`, `..._hdr_usize_mismatch.bin`, fuzz `lzma_rust2_xz_hdr_sizes_and_index_lie_fuzz.xz.bin` | **new** | no |
| **R3** | lzma-rust2 `XzReader`, `XzStream` | **REAL-ACCEPTS-INVALID** | Stream Footer Backward Size never compared with the real Index size. XzReader: `parse_index` return value dropped (`src/xz/reader.rs:388`), `StreamFooter.backward_size` (`src/xz.rs:731`) unused. XzStream: `process_stream_footer` (`src/xz/reader.rs:1372`) ignores bytes 4..8 | `triage/xz/lzma_rust2_xz_backward_size_mismatch.bin` | **new** | no |
| **R4** | lzma-rust2 `LzmaReader` (.lzma) | **REAL-ACCEPTS-INVALID** (low) | With unknown size, an end marker is accepted without checking that the range coder finished (`code == 0`). `src/lzma_reader.rs:544-549` sets `end_reached` and does not call `rc.is_stream_finished()`. `validate_end_condition` (`:483-487`) skips the check because `relaxed_end_cond` defaults to `true`, which the doc says applies only to *known-size* streams. `LzmaStream` rejects the same file correctly | `triage/xz/lzma_rust2_eopm_rc_not_finished.lzma.bin` | **new** (PR #135 added the relaxed/strict switch, but its doc covers known size only) | no |
| R5 | lzma-rust2 `XzReaderMt` | REAL-REJECTS-VALID (side find, not from the fuzzer) | `allow_multiple_streams` is stored but never used. `scan_blocks` (`src/xz/reader_mt.rs:114-185`) pairs the first Stream Header with the last Stream Footer/Index, so any concatenated file fails ("XZ blocks do not end at the index" / "stream header and footer flags mismatch") | `triage/xz/valid_two_streams.xz.bin` | maintainers know: `tests/xz_mt.rs:370` `concatenated_streams_are_not_truncated` accepts an `Err`. No issue filed | no |
| **L1** | lzma-rs xz | REAL-PANIC (overflow-checks/debug only; default release wraps and returns an error) | `(backward_size + 1) << 2` in u32: `src/decode/xz.rs:52` (also `:55`) | `triage/xz/lzma_rs_backward_size_overflow_panic.xz.bin` (32 B) | **duplicate**: gendx/lzma-rs#121 (open), fix PR #122 (open, unmerged) | no |
| **L2** | lzma-rs (.lzma and .xz/LZMA2) | **REAL-ACCEPTS-INVALID** | The range decoder ignores the first init byte. Spec: `b != 0` ⇒ corrupted, and liblzma and lzma-rust2 both reject it. `src/decode/rangecoder.rs:25` (main `:26`) `let _ = dec.stream.read_u8()?;` | `triage/xz/lzma_rs_rc_first_byte_nonzero.lzma.bin`, `..._nonzero.xz.bin`; fuzz `lzma_rs_lzma-accepts_invalid-41-141`, `-42-96`, `lzma_rs_xz-accepts_invalid-31-1540`, `-33-839` | **new** (not reported specifically; generic fuzz-mismatch issue #35 from 2020 has only attachments) | no |
| **L3** | lzma-rs (.lzma, unknown size) | **REAL-ACCEPTS-INVALID** (low) | With unknown size, decoding ends successfully at EOF whenever `code == 0`, with no end marker. `src/decode/lzma.rs:443` (main `:451`) `ProcessingMode::Finish => rangecoder.is_finished_ok()? && ...` breaks the loop. That contradicts the crate's own `UnpackedSize` doc ("assume that there is an end-of-payload marker"). Truncated input is accepted | `triage/xz/lzma_rs_no_eopm_unknown_size.lzma.bin` (18 B, Ok(0)), `lzma_rs_no_eopm_truncated_fuzz.lzma.bin` (Ok(8)); fuzz `-41-9294`, `-42-300` | **new** | no |
| L4 | lzma-rs xz | REAL-REJECTS-VALID (known limitation) | No Stream Padding or concatenated-stream support: `src/decode/xz.rs:88-92` "Unexpected data after last XZ block" | `triage/xz/valid_stream_padding.xz.bin`, `valid_two_streams.xz.bin`; fuzz `lzma_rs_xz-rejects_valid-31-0`, `-33-22` | **duplicate**: #66 (open, 2021), #112 (open) | no |
| B1 | lzma-rs xz | BENIGN (documented/known) | SHA-256 check not implemented (`src/decode/xz.rs` `validate_block_check`) | fuzz `lzma_rs_xz-rejects_valid-31-64`, `-33-148` | known (#32 closed: panic→error) | — |
| B2 | lzma-rs xz | BENIGN (documented/known) | BCJ/Delta filters unsupported ("Unknown filter id 4") | fuzz `lzma_rs_xz-rejects_valid-31-237`, `-33-33` | #115, #94, #98, PRs #120/#101 | — |
| B3 | lzma-rs .lzma | BENIGN (strictness) | Rejects trailing bytes after the end marker. liblzma's `lzma_alone_decoder` stops at the marker, but the **xz CLI also rejects** these files ("Compressed data is corrupt") | fuzz `lzma_rs_lzma-rejects_valid-41-4`, `-42-17` | #89, PRs #90/#117 (opt-in leniency) | — |
| B4 | lzma-rs and lzma-rust2 .lzma | BENIGN (liblzma-specific restriction) | props byte with lc+lp > 4 (e.g. 0x80, 0xd9, 0x55, 0x98). liblzma's `lzma_lzma_lclppb_decode` rejects lc+lp>4 ("format not recognized"). The LZMA SDK spec allows lc≤8, lp≤4 | fuzz `lzma_rs_lzma-accepts_invalid-41-2025`, `-42-1485`; `lzma_rust2_lzma-accepts_invalid-41-341`, `-42-302` | n/a | — |
| B5 | lzma-rust2 .lzma | BENIGN (implementation limit) | Header dict size > `DICT_SIZE_MAX` = 0xFFFFFFF0 rejected ("dict size too large", `src/lzma_reader.rs:16,42,292`; `src/lib.rs:145`), even with no mem limit. Same limit as XZ for Java, which the crate is ported from. The .xz path accepts dict prop 40 (0xFFFFFFFF), see `valid_dict_prop40.xz.bin` | fuzz `lzma_rust2_lzma-rejects_valid-41-5092`, `-42-1277` | n/a | — |
| B6 | lzma-rust2 .lzma | BENIGN (harness mem limit) | `new_mem_limit(.., 1<<18 KiB)` → "needed memory too big for mem_limit_kb"; decodes fine with `u32::MAX` | fuzz `lzma_rust2_lzma-rejects_valid-41-566`, `-42-416` | n/a | — |

Fuzz finds mapped to root causes: `lzma_rust2_lzma-accepts_invalid-41-224` and `-42-102` → R4.
`lzma_rust2_xz-accepts_invalid-31-51624` → R2 (its index agrees with the lying header, so R1 hides it in `XzReader`;
`XzStream` and `XzReaderMt` catch it through their index checks).

## Matrix (crafted repros; identical on release and main)

```
file                                         liblzma   lzma-rs                        rust2 XzReader  rust2 XzStream               rust2 XzReaderMt
lzma_rust2_xz_index_usize_mismatch.bin       Err       Err(index unpacked size)       Ok(6)  BUG      Err(index uncompr. mismatch) Err
lzma_rust2_xz_index_unpadded_mismatch.bin    Err       Err(index unpadded size)       Ok(6)  BUG      Err(index unpadded mismatch) Err
lzma_rust2_xz_hdr_csize_mismatch.bin         Err       Err(Invalid compressed size)   Ok(6)  BUG      Ok(6)  BUG                   Ok(6) BUG
lzma_rust2_xz_hdr_usize_mismatch.bin         Err       Err(Invalid decompressed size) Ok(6)  BUG      Ok(6)  BUG                   Ok(6) BUG
lzma_rust2_xz_backward_size_mismatch.bin     Err       Err(Invalid index size)        Ok(6)  BUG      Ok(6)  BUG                   Err (seeks via it)
valid_control_hello.xz.bin (VALID)           Ok(6)     Ok(6)                          Ok(6)           Ok(6)                        Ok(6)
valid_two_streams.xz.bin (VALID)             Ok(12)    Err L4                         Ok(12)          Ok(12)                       Err R5
valid_stream_padding.xz.bin (VALID)          Ok(6)     Err L4                         Ok(6)           Ok(6)                        Ok(6)

file                                         liblzma         lzma-rs                rust2 LzmaReader  rust2 LzmaStream
lzma_rs_rc_first_byte_nonzero.lzma.bin       Err(data)       Ok(6)  BUG L2          Err               Err
lzma_rs_no_eopm_unknown_size.lzma.bin        Err(prem. eof)  Ok(0)  BUG L3          Err               Err
lzma_rs_no_eopm_truncated_fuzz.lzma.bin      Err(prem. eof)  Ok(8)  BUG L3          Err               Err
lzma_rust2_eopm_rc_not_finished.lzma.bin     Err(data)       Err                    Ok(7)  BUG R4     Err(not properly terminated)
```

---

## Details: REAL items

### R1: lzma-rust2 `XzReader` does not verify Index records against the blocks — NEW

* xz-file-format §4.3/§4.3.2: Unpadded Size and Uncompressed Size of each record must match the real block. liblzma
  (`index_hash`) and lzma-rs (`check_index`) enforce this. lzma-rust2's own `XzStream` enforces it too
  (`src/xz/reader.rs:1290,1311`), and `XzReaderMt` partly does (it seeks by the index).
* `XzReader::parse_index_and_footer` (`src/xz/reader.rs:386`) passes `|_| { number_of_records += 1; Ok(()) }` to
  `parse_index`. Only the record count is compared with `blocks_processed`.
* Impact: a file whose index disagrees with its blocks decodes successfully. This gives a parser differential inside the
  crate: `lzma_rust2::xz_uncompressed_size()` (index-based) returns **5** for
  `lzma_rust2_xz_index_usize_mismatch.bin`, while `XzReader` returns **6** bytes. `XzStream` and liblzma reject the file.
* Repro (68 B; valid "hello\n" stream with the index Uncompressed Size changed 6→5 and the index CRC32 recomputed):
  ```
  00000000: fd37 7a58 5a00 0001 6922 de36 0400 2101  .7zXZ...i".6..!.
  00000010: 1600 0000 0000 0000 0000 0000 e50f 5256  ..............RV
  00000020: 0100 0568 656c 6c6f 0a00 0000 2030 3a36  ...hello.... 0:6
  00000030: 0001 2205 8407 5ef7 9042 990d 0100 0000  .."...^..B......
  00000040: 0001 595a                                ..YZ
  ```
  `lzma_rust2_xz_index_unpadded_mismatch.bin` is the same with Unpadded Size 0x22→0x26 (index bytes `0001 2606 3a93 3b0a`).
* Suggested fix: record `(header_size + compressed_bytes + check_size, uncompressed_bytes)` for each block in `XzReader`.
  The counting reader already knows the compressed bytes, and the checksum path sees the uncompressed bytes. Compare
  each index record in the `parse_index` callback, the way `XzStream::process_index_record_*` does.

### R2: lzma-rust2 never checks Block Header Compressed/Uncompressed Size — NEW

* xz-file-format §3.1.3/§3.1.4: if present, the stored value must match the real size, or the decoder MUST indicate an
  error. liblzma's `block_decoder.c` and lzma-rs (`read_block`) check this.
* `BlockHeader::parse` (`src/xz.rs:219-236`) stores both values. `XzReader::prepare_next_block`
  (`src/xz/reader.rs:245-270`) uses only filters and properties. `XzStream::process_block_header_body` discards them
  (`src/xz/reader.rs:1150`, `let (filters, properties, _) = BlockHeader::parse_from_slice(data)?`). `XzReaderMt` takes
  sizes from the index only.
* Impact: all three decoders accept a header that lies. `XzReader` additionally accepts the fuzz case where header **and**
  index agree with each other but not with the data (`lzma_rust2_xz_hdr_sizes_and_index_lie_fuzz.xz.bin`; header and
  index say 6/2, the real block is 8/4, `XzReader` outputs 4 bytes). The header sizes are also what a streaming consumer
  would use to bound a block, so a lying header is never caught.
* Repro `lzma_rust2_xz_hdr_csize_mismatch.bin` (header Compressed Size 10→11, header CRC recomputed; index correct):
  ```
  00000000: fd37 7a58 5a00 0001 6922 de36 04c0 0b06  .7zXZ...i".6....
  00000010: 2101 1600 0000 0000 0000 0000 dcd1 813b  !..............;
  00000020: 0100 0568 656c 6c6f 0a00 0000 2030 3a36  ...hello.... 0:6
  00000030: 0001 2206 3e56 576e 9042 990d 0100 0000  ..".>VWn.B......
  00000040: 0001 595a                                ..YZ
  ```
  `lzma_rust2_xz_hdr_usize_mismatch.bin`: header Uncompressed Size 6→5 (`04c0 0a05 ... 645c 441b`). liblzma emits
  "hello" (5 bytes) and then fails; lzma-rust2 returns 6 bytes and Ok.
* Suggested fix: keep `compressed_size`/`uncompressed_size` from the parsed header. When a block ends (padding
  consumed), compare them with the counted compressed/uncompressed bytes. Better still, bound the LZMA2 reader by them, as
  liblzma does, and fail as soon as a block would exceed them. Do the same in `XzStream::finish_lzma2_block` and in the
  `XzReaderMt` worker.

### R3: lzma-rust2 `XzReader`/`XzStream` do not verify Backward Size — NEW

* xz-file-format §2.1.2.2: "If the stored value does not match the real size of the Index field, the decoder MUST
  indicate an error." liblzma and lzma-rs check this.
* `parse_index` already returns the index size (`src/xz.rs:761-799`), but `XzReader` drops it (`src/xz/reader.rs:388`)
  and never reads `stream_footer.backward_size`. `XzStream::process_stream_footer` (`src/xz/reader.rs:1372-1392`) checks
  the CRC, magic and flags, but not bytes 4..8, even though it tracks `index_size`.
* Repro `lzma_rust2_xz_backward_size_mismatch.bin` (Backward Size 1→2, footer CRC recomputed):
  ```
  00000030: 0001 2206 3e56 576e 3e30 0d8b 0200 0000  ..".>VWn>0......
  00000040: 0001 595a                                ..YZ
  ```
  (bytes 0..0x2f are the same as `base_hello.xz`). liblzma: data error. lzma-rs: "Invalid index size: expected 12 but
  got 8". lzma-rust2 `XzReader`/`XzStream`: Ok(6). `XzReaderMt` happens to fail because it seeks to the index using
  Backward Size.
* Impact: backward (seek-based) readers, including lzma-rust2's own `XzReaderMt` and `xz_uncompressed_size`, read this
  file differently from forward readers.
* Suggested fix: `if (u64::from(footer.backward_size) + 1) * 4 != index_size { InvalidData }` in both places.

### R4: lzma-rust2 `LzmaReader` accepts an end marker while the range coder is not finished — NEW (low)

* LZMA SDK `LzmaSpec.cpp`: after the marker, `return RangeDec.IsFinishedOK() ? FINISHED_WITH_MARKER : ERROR`
  (`Code == 0`). liblzma checks `rc_is_finished` at the end marker. lzma-rs checks it too (`is_finished_ok`), and so
  does lzma-rust2's own `LzmaStream` ("LZMA stream not properly terminated", `src/lzma_reader.rs:1130`).
* `LzmaReader::read_decode` (`src/lzma_reader.rs:542-549`): with `remaining_size == u64::MAX` and
  `end_marker_detected()`, it sets `end_reached`, normalizes, and checks only for input errors.
  `validate_end_condition` (`:483-487`) returns early because `relaxed_end_cond` defaults to `true`. The
  `set_relaxed_end_condition` doc (`:224-232`) describes relaxed mode as being about *known-size* streams only. With
  `set_relaxed_end_condition(false)` the repro is rejected (with the misleading message "unexpected end of LZMA input").
* Repro (28 B, unknown size, decodes 7 bytes and then an end marker with `code != 0`):
  ```
  00000000: 5d00 0004 00ff ffff ffff ffff ff00 4b18  ].............K.
  00000010: 50c7 1d2f 7dff ffff fc20 c3ee            P../}.... ..
  ```
* Suggested fix: in the EOPM branch, require `self.rc.is_stream_finished()` (after `normalize`), whatever
  `relaxed_end_cond` is, or at least document that relaxed mode also covers end-marker termination. That matches
  `LzmaStream`.

### R5: lzma-rust2 `XzReaderMt` ignores `allow_multiple_streams` (side find)

* `scan_blocks` (`src/xz/reader_mt.rs:114-185`) parses the first Stream Header, then the footer/index found at EOF
  (after skipping padding), and maps that index onto the bytes after the *first* header. With two streams this fails
  ("XZ blocks do not end at the index", or "stream header and footer flags mismatch" when the check types differ).
  `allow_multiple_streams` (`:68,104`) is never read. The doc on `new` says it enables concatenated streams.
* Repro: `valid_two_streams.xz.bin` (two copies of `valid_control_hello.xz.bin`; `xz -t` OK, liblzma → 12 bytes).
* Status: the upstream test `concatenated_streams_are_not_truncated` (`tests/xz_mt.rs:370`) accepts an error, so the
  maintainers know this case is unsupported. It is still a REAL-REJECTS-VALID against the API's own doc. No issue filed.
  The fuzzer does not exercise `XzReaderMt`; this was found while cross-checking.
* Suggested fix: walk streams backwards from EOF (footer → index → stream header via the index's total block sizes,
  as liblzma's `lzma_file_info` / `xz --list` does). Alternatively, return `Unsupported` when `allow_multiple_streams`
  is set and a second stream exists, and document it.

### L1: lzma-rs Backward Size overflow panic — DUPLICATE of gendx/lzma-rs#121 (fix PR #122 open)

* `src/decode/xz.rs:52`: `if index_size as u32 != (backward_size + 1) << 2`, with `backward_size: u32 = 0xFFFF_FFFF`
  → "attempt to add with overflow". This **only panics with overflow checks** (debug builds, or the fuzzer's release
  profile). In a default release build it wraps to 0 and returns `XzError("Invalid index size: expected 0 but got 8")`.
  The Backward Size is read and used *before* the footer CRC32 is verified, so a corrupted footer reaches this code.
* Repro (32 B, empty stream; footer Backward Size = 0xFFFFFFFF, CRC not fixed):
  ```
  00000000: fd37 7a58 5a00 0004 e6d6 b446 0000 0000  .7zXZ......F....
  00000010: 1cdf 4421 1fb6 f37d ffff ffff 0004 595a  ..D!...}......YZ
  ```
* Fix: compute it in u64, `(u64::from(backward_size) + 1) * 4`, and compare with `index_size` as u64. Ideally verify the
  footer CRC first. This is exactly PR #122. Nothing new to report.

### L2: lzma-rs ignores the range-coder init byte — NEW

* LZMA SDK `lzma-specification.txt` / `LzmaSpec.cpp`, `CRangeDecoder::Init`: `if (b != 0 || Code == Range) Corrupted =
  true; return b == 0;`. liblzma's `rc_read_init` returns `LZMA_DATA_ERROR` for a non-zero first byte, and lzma-rust2
  rejects it ("range decoder first byte is not zero").
* `src/decode/rangecoder.rs:25` (0.3.0) / `:26` (main): `let _ = dec.stream.read_u8()?;`. The byte is discarded. This
  applies to .lzma and to every compressed LZMA2 chunk in .xz.
* Repros. `lzma_rs_rc_first_byte_nonzero.lzma.bin` is `printf 'hello\n' | xz --format=lzma` with byte 13 changed
  0x00→0x80; lzma-rs returns "hello\n" Ok, liblzma returns a data error:
  ```
  00000000: 5d00 0080 00ff ffff ffff ffff ff80 3419  ].............4.
  00000010: 49ee 8ddd 3d3a dfff ffdd 1200 00         I...=:.......
  ```
  `lzma_rs_rc_first_byte_nonzero.xz.bin` is 40×'a' with `--check=none`, with the LZMA2 chunk's first range-coder byte
  (offset 0x26) set to 0x80; lzma-rs returns Ok(40):
  ```
  00000020: e000 2700 065d 8030 ee26 0000 0000 0000  ..'..].0.&......
  ```
  Setting the byte back to 0 makes every fuzz find in this class decode identically on all three decoders, which
  confirms it as the only defect in them.
* Impact: lzma-rs accepts corrupt streams that liblzma rejects, which is a differential between lzma-rs and liblzma.
  With `--check=none` .xz there is no other line of defence.
* Suggested fix: `if dec.stream.read_u8()? != 0 { return Err(io::Error::new(InvalidData, "...")) }` (or plumb an
  `error::Error::LzmaError`). Optionally also reject `code == 0xFFFF_FFFF` at init, per the spec's `Code == Range`.

### L3: lzma-rs accepts unknown-size .lzma without an end marker — NEW (low)

* lzma-file-format.txt (quoted in lzma-rs PR #26): "End of Payload Marker is used if and only if Uncompressed Size is
  unknown". In LzmaUtil, `!thereIsSize && status != LZMA_STATUS_FINISHED_WITH_MARK` → `SZ_ERROR_DATA`. liblzma reports
  "premature eof", and xz says "Unexpected end of input". lzma-rs's own `UnpackedSize::ReadFromHeader` doc says
  "assume that there is an end-of-payload marker".
* `src/decode/lzma.rs:443` (0.3.0) / `:451` (main): in `ProcessingMode::Finish` with `unpacked_size == None`, the loop
  breaks as soon as `rangecoder.is_finished_ok()` (`code == 0 && EOF`). No marker is required.
* Repros. `lzma_rs_no_eopm_unknown_size.lzma.bin` (18 B: header + `00 00000000`, no payload, no marker) gives Ok(0):
  ```
  00000000: 5d00 0001 00ff ffff ffff ffff ff00 0000  ]...............
  00000010: 0000                                     ..
  ```
  `lzma_rs_no_eopm_truncated_fuzz.lzma.bin` (25 B) gives Ok(8 bytes). liblzma and lzma-rust2 report truncation for
  both.
* Impact: truncated .lzma input is reported as success whenever the stream is cut at a point where the 32-bit code
  register is 0. That is rare for random truncation (about 2^-32), but trivial to construct and common when there is
  zero padding.
* Suggested fix: with unknown size, finish only on the end marker (`ProcessingStatus::Finished`). Reaching EOF without it
  should return an error such as "missing end-of-stream marker". The `Partial`/stream API can keep its current
  behaviour behind `allow_incomplete`.

### L4: lzma-rs rejects Stream Padding and concatenated streams — DUPLICATE (#66, #112)

* xz-file-format §2 / §2.2: a file is one or more Streams, optionally separated or followed by Stream Padding (4-byte
  multiples of 0x00). Decoders are expected to handle both, and xz / liblzma (`LZMA_CONCATENATED`) do. Real-world
  impact: Debian/Ubuntu `Packages.xz` files (#66, #112).
* `src/decode/xz.rs:88-92`: after the first footer, any byte → "Unexpected data after last XZ block". The README
  only says "a subset of the .xz file format".
* Repros: `valid_stream_padding.xz.bin` (control + 4 zero bytes), `valid_two_streams.xz.bin`.
* Fix: loop `decode_stream` while input remains, skipping 4-byte groups of zeros. Error if the padding length is not a
  multiple of 4, or if a non-zero byte is not `FD 37 7A 58 5A 00`.

## Minor notes (not filed as findings)

* lzma-rust2 `src/range_dec.rs:433,451`: the error text "first byte is 0" means the opposite ("first byte is not 0").
  Only the message is wrong; the check itself is correct.
* lzma-rust2 known-size `LzmaReader` accepts a stream without checking the range-coder end state by default
  (`relaxed_end_cond = true`). This is documented, so it is BENIGN.
* lzma-rs, known size: after reaching the declared size it does not consume or validate an optional end marker or
  trailing bytes (PR #26 design). This is lenient and consistent with liblzma's `lzma_alone`.

## Additional fuzzing performed

`dfuzz` with seeds 33, 36 (xz: lzma_rs_xz, lzma_rust2_xz) and 42 (lzma), all 319 xz / 174 lzma corpus seeds, about 25 min
each on ≤3 cores (logs: `triage/xz/fuzzlogs/`; finds in `fuzz/finds/{xz,lzma}/*-3[36]-*`, `*-42-*`). Note: `Rng(seed | 1)`
makes even seeds equal to the next odd seed, so seed 32 duplicated seed 33 and was replaced by 36. Result: **no new root causes**. Every new find maps onto
the table: lzma_rs_xz rejects_valid → L4, B1, B2 (incl. "Unknown filter id 3" = Delta, `-36-40`); accepts_invalid → L2
(`-33-839`, `-36-1555`); panic → L1 (`-33-21035`, `-36-11501`); lzma_rust2_xz accepts_invalid → R2/R1 (`-33-89449`, header+index
say compressed 6 / actual 5; `-36-61792`); lzma finds → L2, L3, B3, B4, B5, B6, R4. No mismatch (both Ok, different
bytes), hang, or slow-input finds for either crate in any run, and no lzma-rust2 panics.
