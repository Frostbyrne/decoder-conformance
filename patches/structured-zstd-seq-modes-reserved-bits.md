**fix(decoding): reject reserved bits in Symbol_Compression_Modes**

`SequencesHeader::parse_from_header` stores the `Symbol_Compression_Modes` byte as-is (`CompressionModes(source[n])`, at all three `Number_of_Sequences` widths). `CompressionModes` only ever reads bits 7-2, so a block whose `Reserved` bits (1-0) are set is decoded as if they were clear. libzstd refuses such a block as corrupted. ruzstd had the same bug (KillingSpark/zstd-rs#136, fixed in #137).

Minimal repro (25 bytes). This is `abcdefgh_abcdefgh_abcdefgh_` compressed with `zstd -19 --no-check`, which gives a single-segment frame with one compressed block of 10 raw literals and one sequence. Byte 21 (`Symbol_Compression_Modes`) is changed from `00` to `01`:

```
28 b5 2f fd 20 1b 85 00 00 50 61 62 63 64 65 66 67 68 5f 61 01 [01] 9c 0b 12
```

With byte 21 = `00` (the unmodified `zstd` output), every decoder returns the 27-byte input.

| decoder | byte 21 = `01` (also `02`, `03`) |
|---|---|
| `zstd -dc` 1.5.7 / libzstd 1.6.0 | `Data corruption detected` |
| ruzstd master | `SequencesHeaderParseError(ReservedBitsSet { .. })` |
| structured-zstd main (c743f3fe) and 0.4.4 | `Ok` (27 bytes) |
| structured-zstd with this patch | `SequencesHeaderParseError(ReservedBitsSet { got: 1 })`, `ErrorCode::CorruptionDetected` |

Spec: RFC 8878 §3.1.1.3.2.1 (Sequences Section Header, `Symbol_Compression_Modes`): bits 1-0 are `Reserved`, and "The last field, `Reserved`, must be all-zeroes."

The change:
- `CompressionModes::parse(byte)` (private) returns `SequencesHeaderParseError::ReservedBitsSet { got }` when `byte & 0b11 != 0`. `parse_from_header` uses it at the three places that read the modes byte.
- `SequencesHeaderParseError` is `#[non_exhaustive]`, so the new variant is not breaking. Through `FrameDecoderError::code()` it maps to `ErrorCode::CorruptionDetected`, which is what libzstd returns for this block.
- The existing unit test `repeat_after_predefined_keeps_reading_the_cache` used the modes byte `0xFF` to mean "LL, OF and ML all Repeat", which sets the reserved bits. It now uses `0xFC`, which has the same three modes.
- Performance: the check adds one compare-and-branch per compressed block with sequences, on the header-parsing path, not in a per-sequence or per-byte loop. I did not benchmark it.

Tests:
- New `reserved_symbol_compression_modes_bits_are_refused` (`frame_decoder/tests.rs`). It decodes the clean frame, then expects `ReservedBitsSet { got }` and `ErrorCode::CorruptionDetected` for reserved values `0b01`, `0b10` and `0b11`. It fails on main (the frame decodes) and passes with the patch.
- `cargo test -p structured-zstd --features hash,std,dict-builder`: all 1531 lib tests pass (1 ignored, as on main), and so do the 120 doc tests. In the binary's tests, 349 pass. The other 2, in `interrupt::tests`, fail under the plain `cargo test` harness. Their module doc says they "are sound only with a process per test, which is how nextest runs them", and they do not touch decoding. I did not run them under nextest. The `pointer_provenance` and `workspace_no_alloc` integration targets were not run either: my machine ran out of disk space while building them. Neither involves sequence-header parsing.
- `cargo clippy -D warnings` is clean with `--features hash,std,dict-builder` and with `--no-default-features`. `rustfmt --check` is clean on the touched files.
- Corpus check: I decoded 522 `.zst` files with the patched crate and compared the output with `zstd -dc`. The files cover CLI levels 1-19, `--long`, `--no-check`, `--no-content-size`, multi-frame and skippable frames, and 29 dictionary frames. I used `FrameDecoder::decode_all` (with the dictionary where needed) and, for the 493 non-dictionary files, `StreamingDecoder::read_to_end`. All 1015 results match. The repro and its `0b11` variant are rejected, and the control decodes.

I found this by differential testing of structured-zstd against libzstd. The patch and this description were written with an AI assistant (Claude). I checked the repro and the results above against the C reference (libzstd / `zstd` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
