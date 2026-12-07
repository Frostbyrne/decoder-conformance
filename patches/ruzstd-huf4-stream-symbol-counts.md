**Enforce the per-stream symbol count in 4-stream Huffman literals**

When literals are Huffman-coded in 4 streams, `decompress_literals` decodes each stream until its bits run out and then checks only the total (`DecodedLiteralCountMismatch`). The format fixes how many symbols each stream holds: `(Regenerated_Size + 3) / 4` for the first three streams and the remainder for the fourth. A literals section that splits the symbols differently is corrupt, but ruzstd decodes it, as long as every stream is consumed exactly and the total matches.

Minimal repro (25 bytes): a single-segment frame with FCS 16 and one compressed block. The literals are Huffman-coded in 4 streams with `Regenerated_Size` 16, using direct weights that give 1-bit codes for symbols 0 and 1. There are no sequences. The streams hold 5, 3, 4 and 4 symbols instead of 4, 4, 4 and 4:

```
28 b5 2f fd 20 10 | 85 00 00 | 06 01 03 | 80 10 | 01 00 01 00 01 00 | 2d 09 1c 13 | 00
frame header        block hdr  lit hdr    tree    jump table          streams       nbSeq=0
```

The control frame differs only in the streams (`16 19 1c 13`, 4 symbols each). It decodes to the same 16 bytes in libzstd, structured-zstd and ruzstd.

| decoder | repro |
|---|---|
| `zstd -dc` 1.5.7 / libzstd 1.6.0 | `Data corruption detected` |
| structured-zstd 0.4.4 | `DecompressLiteralsError(BitstreamReadMismatch { .. })` |
| ruzstd master (881ce5d) | `Ok` (16 bytes) |
| ruzstd with this patch | `DecompressLiteralsError(DecodedLiteralCountMismatch { decoded: 5, expected: 4 })` |

Spec (`zstd_compression_format.md`, RFC 8878 §3.1.1.3.1 / §4.2.2):
- Literals section: "The decompressed size of _each_ stream is equal to `(Regenerated_Size+3)/4`, except for the last stream which may be up to 3 bytes smaller, to reach a total decompressed size as specified in `Regenerated_Size`."
- Huffman-coded streams: "The process continues up to reading the required number of symbols per stream. If a bitstream is not entirely and exactly consumed, hence reaching exactly its beginning position with _all_ bits consumed, the decoding process is considered faulty."

The change: the decoding loop is unchanged. After a stream is decoded and the existing `BitstreamReadMismatch` check passes, the number of symbols that stream produced is compared with its required count. A mismatch returns the existing `DecodedLiteralCountMismatch` error, now with per-stream values. So no new error variant is added. Requiring both exact consumption and the exact count is the same as the spec's count-driven decoding: a stream accepted one way is accepted the other way. The 1-stream path and the final total check are unchanged. There is also a Changelog entry.

Tests:
- New `test_huffman_4_streams_decode_symbols_per_stream` decodes the control frame and checks its output, then expects `DecodedLiteralCountMismatch { decoded: 5, expected: 4 }` for the repro. It fails on master and passes with the patch.
- `cargo test` in `ruzstd/` passes (77 unit tests, 7 doc tests). This includes the decodecorpus files and the dictionary tests.
- I decoded 522 `.zst` files with the patched crate (zstd CLI levels 1-19, `--long`, `--no-check`, `--no-content-size`, multi-frame, skippable frames, dictionary frames) and compared the output with `zstd -dc`. Each file was decoded with two drain patterns, and the output matched in all 1044 runs.

I found this by differential testing of ruzstd against libzstd. The repro is hand-made, not a fuzzer find. The patch and this description were written with an AI assistant (Claude). I checked the repro and the results above against the C reference (libzstd / `zstd` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
