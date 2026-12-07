# zstd differential-fuzzing triage: ruzstd / structured-zstd vs libzstd

Versions tested:
- **ruzstd 0.9.1** (crates.io latest) and **ruzstd git master `881ce5d`** (2026-11-17, `third_party/ruzstd-main`)
- **structured-zstd 0.4.4** (crates.io latest) and **git main `c743f3fe`** (2026-12-04, `third_party/structured-zstd-main`)
- Reference: libzstd 1.6.0 via `zstd` crate 0.14.5 (`window_log_max(31)`), cross-checked with the `zstd` 1.5.7 CLI.
- Spec: `third_party/zstd_compression_format.md` (facebook/zstd `dev`, equivalent to RFC 8878 for these sections).

Tools (all inside this project):
- `triage/ztool` – Rust crate that runs all decoders, both released and main versions (`ztool show <files>`), plus
  a minimizer (`ztool min`, ddmin with a fixed signature) and a second fuzzer (`ztool fuzz`, same mutator as
  `fuzz/`, but against the main versions and with the known-benign classes filtered out).
- `triage/tools/craft.py` – builds every hand-made minimal reproducer below. Hand-crafting gave cleaner results than
  ddmin, because every corpus frame has a checksum and almost any deletion changes libzstd's error text.
- `triage/tools/zparse.py` (frame/block header dumper), `split_blocks.py` (moves the first k blocks of a frame into
  a frame of their own), `huf_weights.py` / `huf_streams.py` (Huffman weight and 4-stream decoding, count-driven
  vs bit-driven).

`ruzstd` below means `FrameDecoder` driven over all frames, as in `fuzz/src/main.rs`. `ruzstd_stream` means
`ruzstd::decoding::StreamingDecoder`, which reads one frame only.

## Summary table

| id | target | class | root cause (source file:line) | minimized repro | upstream duplicate | fixed on main? |
|----|--------|-------|-------------------------------|-----------------|--------------------|----------------|
| Z1 | ruzstd | REAL – accepts invalid (spec MUST, low) | `Frame_Header_Descriptor` reserved bit 3 is never checked: `FrameDescriptor::reserved_flag()` is `#[expect(dead_code)]` (`src/decoding/frame.rs:180`, never called from `read_frame_header`, `frame.rs:6`) | `triage/zstd/ruzstd-fhd-reserved-bit.bin` (12 B) | **#140**, same issue. Its reporter closed it as "completed" on 2026-12-06 with no linked commit, and master `881ce5d` still accepts the frame | **No** |
| Z2 | ruzstd | REAL – accepts invalid (spec MUST, low) | 4-stream Huffman literals are decoded until each stream runs out of bits. The per-stream symbol count `(Regenerated_Size+3)/4` is never enforced, only the total (`src/decoding/literals_section_decoder.rs:112-121`, same lines in 0.9.1 and master) | `triage/zstd/huf4-stream-counts-shifted.bin` (25 B) | none found | **No** |
| Z3 | ruzstd | REAL – accepts invalid (spec MUST, low). The outcome also depends on which API is used | Match offsets are never checked against `Window_Size`. `DecodeBuffer::repeat` (`src/decoding/decode_buffer.rs:79-81`) only compares with the bytes it still holds, so the result depends on how much the caller has drained: `FrameDecoder`/`decode_all` accept, `StreamingDecoder` fails with a misleading `NotEnoughBytesInDictionary` | `triage/zstd/ruzstd-offset-beyond-window.bin` (25 B) | none found | **No** |
| Z4 | ruzstd 0.9.1 | REAL – accepts invalid / memory-bound bypass (medium) | Literals skip the `Block_Maximum_Size` check: a block with 0 sequences pushes all its literals unchecked (`block_decoder.rs:205`), and literals left after the last sequence are added after the check (`sequence_execution.rs:50-54`) | `triage/zstd/ruzstd091-block-max-literals.bin` (12 B), `…-1k-window.bin` (13 B) | **PR #128** (merged 2026-10-16) | **Yes, on master**, not yet released (crates.io latest is still 0.9.1) |
| Z5 | structured-zstd | REAL – accepts invalid (spec MUST, low) | The `Reserved` bits (1-0) of `Symbol_Compression_Modes` are never checked: `CompressionModes(source[n])` is stored as-is (`src/blocks/sequence_section.rs:130,149,161` in 0.4.4 and main) | `triage/zstd/sz-seq-modes-reserved-bits.bin` (25 B) | none in structured-zstd. The same bug in ruzstd was #136, fixed by PR #137, so ruzstd 0.9.1 accepts the frame and master rejects it | **No** |
| Z6 | ruzstd | REAL? – accepts invalid (low; only partly spec-mandated) | The declared `Frame_Content_Size` is never compared with the decoded size, whether the frame decodes to fewer bytes or more (`src/decoding/frame_decoder.rs:347`: the last-block path has no comparison) | `triage/zstd/ruzstd-fcs-short.bin` (12 B), `ruzstd-fcs-exceeded.bin` (18 B) | none found | **No** |
| B1 | both | BENIGN | Content checksum mismatch is accepted. ruzstd leaves verification to the caller (`get_checksum_from_data` / `get_calculated_checksum`), and structured-zstd defaults to `ContentChecksum::EmitOnly` (documented, `frame_decoder.rs:239-253`; `Verify` mode exists). The spec allows a decoder to ignore the checksum ("It may also ignore informative fields, such as checksum") | `triage/zstd/checksum-not-verified.bin` | ruzstd #127 (open, about `StreamingDecoder`/CLI) | n/a |
| B2 | both | BENIGN | Window > 128 MiB rejected (`WindowSizeTooBig`): a documented, configurable limit (`FrameDecoder::set_max_window_size` in both crates). The spec lets decoders reject large windows. libzstd's own default limit is also 2^27; the harness raised it to 2^31 | `fuzz/finds/zstd/*rejects_valid-12-35892.bin` | n/a | n/a |
| B3 | ruzstd | BENIGN (harness artifact) | Empty input: the harness loop returns `Ok([])` without calling `reset()`. `StreamingDecoder`/`reset` do return `UnexpectedEof` | `fuzz/finds/zstd/ruzstd-accepts_invalid-11-656.bin` (0 B) | n/a | n/a |
| B4 | both | BENIGN (reference leniency) | "rejects_valid" from the second fuzz run: one flipped bit in the FSE-compressed Huffman weights gives a table under which the 4 literal streams do **not** end exactly at their segment counts. The spec says that is faulty. libzstd's fast HUF path (`HUF_decompress4X1_usingDTable_internal_fast`) only checks output lengths, not full bitstream consumption, so it accepts. Both Rust decoders are spec-correct here | `triage/zstd/libzstd-lenient-huf-stream-end.bin` (42 KB, a single block) | n/a | n/a |

The ruzstd-main fuzz run also showed no panics, hangs or wrong-output mismatches. None appeared in either crate,
released or main, in any run, even with `overflow-checks` and `debug-assertions` enabled.

Note on the reference: libzstd itself also accepts the Z3 frame (offset beyond `Window_Size`). Its streaming
buffer keeps more than one window, and it only checks offsets against the start of that buffer. Z3 is therefore
a spec-only finding. structured-zstd rejects the frame (`OffsetTooBig`), which is the correct behavior.

---

## Z1 – ruzstd ignores the reserved bit of `Frame_Header_Descriptor`

Repro `triage/zstd/ruzstd-fhd-reserved-bit.bin`:
```
28 b5 2f fd  28  03  19 00 00  61 62 63
magic        FHD FCS raw-last  "abc"
FHD = 0x28 = Single_Segment_flag | Reserved_bit
```
Control (`control-valid-abc.bin`): the same frame with FHD `0x20` decodes to "abc" in every decoder.

| decoder | result |
|---|---|
| libzstd | `Unsupported frame parameter` |
| structured-zstd 0.4.4 / main | `InvalidFrameDescriptor(ReservedBitSet)` |
| ruzstd 0.9.1 / master | `Ok("abc")` |

Spec (§ Frame_Header_Descriptor, `Reserved_bit`; RFC 8878 §3.1.1.1.1.4): "Its value must be zero. A decoder
compliant with this specification version must ensure it is not set. This bit may be used in a future revision,
to signal a feature that must be interpreted to decode the frame correctly."

Fix: in `read_frame_header` (`ruzstd/src/decoding/frame.rs`), return a new
`ReadFrameHeaderError::ReservedBitSet` (or similar) when `desc.reserved_flag()` is true, and drop the
`#[expect(dead_code)]`.

Upstream: **duplicate of KillingSpark/zstd-rs#140**, which carries the identical 12-byte frame. Its author closed
it as "completed" on 2026-12-06, but there is no fix commit and master `881ce5d` (the latest commit, fetched today)
still accepts the frame. If anything is done upstream, it should be a request to reopen #140, not a new issue.

## Z2 – ruzstd does not enforce per-stream symbol counts in 4-stream Huffman literals

Repro `triage/zstd/huf4-stream-counts-shifted.bin` (25 B):
```
28 b5 2f fd 20 10 | 85 00 00 | 06 01 03 | 80 10 | 01 00 01 00 01 00 | 2d 09 1c 13 | 00
magic  FHD FCS=16  cmp-last   lit hdr    tree    jump table           streams       nbSeq=0
                   size 16    Compressed, 4 streams, Regenerated_Size 16, Compressed_Size 12
tree = direct weights: symbol 0 weight 1 (+ inferred symbol 1 weight 1) -> 1-bit codes
```
The 16 literals are split over the streams as 5/3/4/4 symbols instead of the mandated 4/4/4/4. Each stream is
still exactly consumed, and the total is still 16.
Control `control-valid-huf4.bin` (streams `16 19 1c 13`, a 4/4/4/4 split) decodes identically everywhere.

| decoder | result |
|---|---|
| libzstd | `Data corruption detected` |
| structured-zstd 0.4.4 / main | `DecompressLiteralsError(BitstreamReadMismatch { read_til: 0, expected: -1 })` |
| ruzstd 0.9.1 / master | `Ok(16 bytes)` |

Spec (§ Huffman-coded Streams / Jump Table): the first three streams each hold `(Regenerated_Size+3)/4` symbols
and the fourth holds the rest. "The process continues up to reading the required number of symbols per stream. If a
bitstream is not entirely and exactly consumed, hence reaching exactly its beginning position with all bits
consumed, the decoding process is considered faulty."

Root cause: `literals_section_decoder.rs:112-121` loops `while br.bits_remaining() > -max_num_bits` for each
stream, so the number of symbols is whatever the bits happen to yield. Only the total is checked afterwards
(`DecodedLiteralCountMismatch`, line 150).

Fix: decode exactly `segment = (regenerated_size+3)/4` symbols from streams 1-3 and `regenerated_size - 3*segment`
from stream 4. Then require `bits_remaining() == -max_num_bits` for each stream. structured-zstd already works
this way.

Impact: low. The output is the concatenation of the streams, so there is no memory-safety issue, but malformed
data is accepted that libzstd and structured-zstd reject. Upstream: no duplicate found in issues or PRs (searched
"huffman stream", "streams", "literal stream"). Open PR #130 touches this file but does not add per-stream counts.

## Z3 – ruzstd does not reject offsets larger than `Window_Size`, and the result depends on the API used

Repro `triage/zstd/ruzstd-offset-beyond-window.bin` (25 B):
```
28 b5 2f fd 00 00 | 42 1f 00 61 | 42 1f 00 62 | 45 00 00 | 00 | 01 54 00 0a 01 | df 05
magic FHD WD=1KiB   RLE 1000x'a'  RLE 1000x'b'  cmp-last   0 lits  1 seq; LL/OF/ML RLE modes; OF code 10, ML code 1
bitstream: OF extra = 479 -> Offset_Value 1503 -> offset 1500 (> Window_Size 1024), match length 4
```
Control `control-offset-within-window.bin` (offset 1000) decodes identically everywhere.

| decoder | result |
|---|---|
| libzstd (stream API and 1.5.7 CLI) | `Ok(2004 bytes)` (lenient, see note above) |
| structured-zstd 0.4.4 / main | `DecodebufferError(OffsetTooBig { offset: 1500, buf_len: 1024 })` |
| ruzstd `FrameDecoder` with large `UptoBytes` batches, and `FrameDecoder::decode_all_to_vec` (0.9.1 / master) | `Ok(2004 bytes)` |
| ruzstd `StreamingDecoder` (0.9.1) | `DecodebufferError(NotEnoughBytesInDictionary { got: 0, need: 476 })` |

Spec (§ Sequence Execution): "all offsets leading to previously decoded data must be less than or equal to
`Window_Size` defined in `Frame_Header_Descriptor`."

Root cause: `DecodeBuffer::repeat` (`decode_buffer.rs:79-81`) only compares the offset with `self.buffer.len()`,
i.e. how much the caller happens to have left in the buffer, and treats anything beyond that as a dictionary
reference. `execute_sequences` (`sequence_execution.rs:30-38`) checks only for a zero offset. As a result:
1. Data the spec calls corrupt is accepted whenever the caller has not drained the buffer.
2. The same frame decodes or fails depending on the read pattern (`StreamingDecoder` drains down to the window
   after each read).
3. The error from `StreamingDecoder` blames a missing dictionary, which is misleading.

Fix: in `execute_sequences`, reject `actual_offset > window_size` with a dedicated error, while the total output so
far is ≤ window size and no dictionary is in use. More precisely, reject when the offset exceeds
`min(window_size, total_output + dict_content_len)`, using the window carried by the frame header. libzstd's
leniency is not a reason to keep this: decoding should not depend on how the caller drains the buffer.

Upstream: no duplicate (searched "offset window", "Window_Size offset"). PR #138 (flat buffer) does not add this
check.

## Z4 – ruzstd 0.9.1: literals bypass the `Block_Maximum_Size` limit (fixed on master)

Repro `triage/zstd/ruzstd091-block-max-literals.bin` (12 B):
```
28 b5 2f fd 20 04 | 1d 00 00 | 31 61 | 00
FHD single-segment, FCS = Window_Size = 4 -> Block_Maximum_Size = 4
compressed last block, 3 bytes: RLE literals, Regenerated_Size 6 ('a'); Number_of_Sequences 0
```
A variant with an ordinary 1 KiB window, `ruzstd091-block-max-literals-1k-window.bin`
(`28 b5 2f fd 00 00 25 00 00 05 7d 61 00`), regenerates 2000 bytes from a 4-byte block body.

| decoder | result |
|---|---|
| libzstd | `Data corruption detected` |
| structured-zstd | `ExpandsPastBlockMaximum { size: 6, maximum: 4 }` |
| ruzstd 0.9.1 | `Ok(6 bytes)` / `Ok(2000 bytes)` |
| ruzstd master | `DecompressedSizeTooLarge { max: 4, at_least: 6 }` (correct) |

Spec (§ Block_Content and Block_Maximum_Size): "Both the Block_Content and the decompressed size of any block in
the frame must be no larger than Block_Maximum_Size."

Root cause (0.9.1): `block_decoder.rs:205` pushes the literals of a block with zero sequences without checking
them, and `sequence_execution.rs:50-54` adds the literals left after the last sequence after the
`TooManyBytesGenerated` check. A short block can therefore regenerate up to 2^20 literal bytes. That breaks the
"window + one block" memory bound that the 0.9.1 limit was meant to guarantee. The original fuzz find
`fuzz/finds/zstd/ruzstd-accepts_invalid-11-15181.bin` is this bug.

Upstream: **fixed by KillingSpark/zstd-rs PR #128** (merged 2026-10-16) but not released. crates.io still serves
0.9.1, so the useful step upstream would be asking for a 0.9.2 release, not a new report.

## Z5 – structured-zstd ignores the reserved bits of `Symbol_Compression_Modes`

Repro `triage/zstd/sz-seq-modes-reserved-bits.bin` (25 B). This is a valid 1-sequence frame produced by
`zstd -19 --no-check` from `abcdefgh_abcdefgh_abcdefgh_`, with byte 21 (Symbol_Compression_Modes) changed from
`00` to `01`:
```
28 b5 2f fd 20 1b 85 00 00 50 61 62 63 64 65 66 67 68 5f 61 01 [01] 9c 0b 12
```
Control `control-valid-1seq.bin` (byte 21 = `00`) decodes to 27 bytes everywhere. `sz-seq-modes-reserved-bits-3.bin`
sets both reserved bits.

| decoder | result |
|---|---|
| libzstd | `Data corruption detected` |
| ruzstd master | `SequencesHeaderParseError(ReservedBitsSet { got: 1 })` |
| ruzstd 0.9.1 | `Ok(27 bytes)` (fixed on master by PR #137 / issue #136) |
| structured-zstd 0.4.4 / main | `Ok(27 bytes)` |

Spec (§ Sequences Section Header, Symbol compression modes): "The last field, Reserved, must be all-zeroes." libzstd
treats a nonzero value as corruption.

Root cause: `structured-zstd/zstd/src/blocks/sequence_section.rs:130,149,161` store
`CompressionModes(source[n])` without validation. `CompressionModes` only ever decodes bits 7-2.

Fix: port ruzstd's #137, i.e. a `CompressionModes::parse(byte) -> Result<_, SequencesHeaderParseError>` that rejects
`byte & 0b11 != 0`. Both original fuzz finds, `structured_zstd-accepts_invalid-11-22670.bin` and `-12-6395.bin`,
reduce to this. Clearing the two bits in 11-22670 makes all decoders agree.

Upstream (structured-world/structured-zstd): no duplicate. Searched "reserved", "Symbol_Compression_Modes",
"compression modes". The only hit, #559, covers the frame-descriptor reserved bit, which structured-zstd does check.

## Z6 – ruzstd does not compare the decoded size with `Frame_Content_Size`

Repros:
- `triage/zstd/ruzstd-fcs-short.bin`: `28 b5 2f fd 20 05 19 00 00 61 62 63` (FCS 5, frame decodes to "abc").
- `triage/zstd/ruzstd-fcs-exceeded.bin`: `28 b5 2f fd 20 04 18 00 00 61 62 63 19 00 00 64 65 66` (single-segment, FCS = Window_Size = 4, two
  3-byte raw blocks, so 6 bytes are regenerated).

| decoder | result |
|---|---|
| libzstd | `Data corruption detected` (both). The fuzz finds where the excess comes from sequences give `Destination buffer is too small` |
| structured-zstd | `Frame content size mismatch (corrupt frame): declared 5 bytes, blocks summed to 3 bytes` / `declared 4, … 6` |
| ruzstd 0.9.1 / master | `Ok(3 bytes)` / `Ok(6 bytes)` |

Spec status: the format document describes `Frame_Content_Size` as "the original (uncompressed) size" but never
says a mismatch is corruption. The short case is therefore not strictly spec-mandated. The exceeded case does
conflict with the single-segment rules: "data must be regenerated within a single continuous memory segment… the
decoder must allocate a memory segment of size equal or larger than Frame_Content_Size", and Window_Size =
Frame_Content_Size. libzstd and structured-zstd both reject both cases. ruzstd silently returns truncated output
for frames that declare a larger size, and does not verify the checksum by default (B1), so for typical
`FrameDecoder`/`StreamingDecoder` users the truncation goes undetected.

Root cause: no comparison anywhere. `frame_decoder.rs:347` (0.9.1, the last-block branch of `decode_blocks`) marks
the frame finished without comparing `decoder_scratch.buffer.total_output_counter` with
`frame_header.frame_content_size()` when FCS is present.

Fix: when the last block is decoded and FCS is declared, return an error if the totals differ. For single-segment
frames, also fail as soon as the running total exceeds FCS, which also bounds memory.

This is the weakest finding and could be filed as a hardening request. Fuzz finds:
`ruzstd-accepts_invalid-11-11.bin`, `-12-1.bin`, `-12-7540.bin`, `ruzstd_main-21-1604.bin`, `-21-110.bin`, `-23-65.bin`.
Upstream: no duplicate (searched "content size", "Frame_Content_Size", "frame size").

---

## Mapping of the original fuzz finds (`fuzz/finds/zstd/`)

| file | root cause |
|---|---|
| ruzstd-accepts_invalid-11-2, -12-10; structured_zstd-accepts_invalid-11-2, -12-10 | B1 (checksum) |
| ruzstd-accepts_invalid-11-11, -12-1 | Z6 (FCS larger than output) |
| ruzstd-accepts_invalid-12-7540 | Z6 (output exceeds single-segment FCS) |
| ruzstd-accepts_invalid-11-15181 | Z4 (fixed on master; master now rejects it) |
| ruzstd-accepts_invalid-11-929, -12-5250 | Z1 |
| ruzstd-accepts_invalid-11-656, -12-768 | B3 (empty input) |
| ruzstd/structured_zstd-rejects_valid-11-128364, -12-35892 | B2 (window 512/576 MiB) |
| structured_zstd-accepts_invalid-11-22670, -12-6395 | Z5 |

Second fuzz run with `ztool fuzz` against the **main** versions: 3 processes for about 25 minutes, seeds 21/22/23,
all 493 non-dictionary files in `corpus/zstd/`, known-benign classes filtered out. Finds are in
`triage/zstd/fuzz_finds/` and logs in `fuzz/logs/zstd_triage_{21,22,23}.log`. It turned up B4 and found Z1/Z5/Z6
again. It found no new target bug, no panics and no slow inputs. Z2 and Z3 were found by targeted hand-crafting,
not by the fuzzer.
