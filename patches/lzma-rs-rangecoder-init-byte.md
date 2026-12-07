**Reject a non-zero first byte in the range decoder input**

The range-coded data of an LZMA stream starts with five bytes: one byte that is always `0x00`, then the initial 32-bit `code`. `RangeDecoder::new` reads the first byte with `let _ = dec.stream.read_u8()?;` and discards it. Corrupt input with a non-zero first byte is therefore decoded as if the byte were zero. This affects `.lzma` files and every compressed LZMA2 chunk in `.xz` files, because each such chunk re-initializes the range decoder. With `--check=none` `.xz` files nothing else catches the corruption.

Minimal repros:

1. `printf 'hello\n' | xz --format=lzma` with byte 13 (the first range-coder byte) changed from `00` to `80`:
   ```
   5d 00 00 80 00 ff ff ff ff ff ff ff ff 80 34 19
   49 ee 8d dd 3d 3a df ff ff dd 12 00 00
   ```
2. 40 × `a` compressed with `xz --check=none`, with the first range-coder byte of the LZMA2 chunk (offset `0x26`) changed from `00` to `80`:
   ```
   fd 37 7a 58 5a 00 00 00 ff 12 d9 41 04 c0 0e 28
   21 01 16 00 00 00 00 00 00 00 00 00 f4 f8 ba f6
   e0 00 27 00 06 5d 80 30 ee 26 00 00 00 00 00 00
   00 01 22 28 f1 5b 81 b2 06 72 9e 7a 01 00 00 00
   00 00 59 5a
   ```

| decoder | repro 1 (`.lzma`) | repro 2 (`.xz`) |
|---|---|---|
| `xz` 5.8.3 / liblzma | `Compressed data is corrupt` | `Compressed data is corrupt` |
| lzma-rs master (1f14478) | `Ok("hello\n")` | `Ok` (40 bytes) |
| lzma-rs with this patch | `lzma error: range decoder first byte is not zero` | `lzma error: range decoder first byte is not zero` |

With the byte set back to `00`, both files decode correctly in every decoder.

Reference / spec:
- LZMA SDK, `lzma-specification.txt` / `LzmaSpec.cpp`: `CRangeDecoder::Init` reads the first byte and the 4 code bytes, then sets `Corrupted = true` when `b != 0 || Code == Range`.
- liblzma `rc_read_init` (`src/liblzma/rangecoder/range_decoder.h`) returns `LZMA_DATA_ERROR` when the first of the 5 init bytes is not `0x00`. That function is used for both LZMA1 and LZMA2.

The change:
- `RangeDecoder::new` returns an `io::Error` of kind `InvalidData` when the first byte is not zero.
- `LzmaDecoder::decompress` (used by `lzma_decompress*`) and the LZMA2 chunk decoder report that error as an `LzmaError` with its own message. Without this, they would wrap it as "LZMA stream/input too short".
- `Stream::read_header` used to treat any `RangeDecoder::new` failure as "need more input". It now treats `InvalidData` as a fatal error, so the streaming API rejects the input immediately, with any chunking, instead of waiting for more data.
- The second condition in `LzmaSpec.cpp`, `Code == Range` (`0xFFFFFFFF`), is left out to keep the change minimal.

The internal test `decode::stream::test::test_stream_corrupted` writes `"corrupted bytes here …"`. Its first range-coder byte is `'r'`, so the stream is now rejected at initialization instead of failing later with "beyond output size". The test's expected message is updated accordingly.

Tests:
- New `decompress_range_coder_first_byte_not_zero` (`tests/lzma.rs`). It checks that the unmodified file decodes, via the one-shot API, the stream API and liblzma. It then checks that the modified file is rejected by liblzma, by `lzma_decompress`, and by the stream API with chunk sizes 1 and whole-input.
- New `test_xz_range_coder_first_byte_not_zero` (`tests/xz.rs`) does the same for the `.xz` file.
- Both tests fail on master and pass with the patch.
- `cargo test --features stream,raw_decoder` passes: 39 unit, 17 lzma, 3 lzma2 and 9 xz tests.
- Corpus check: I decoded 174 `.lzma` files (xz presets 0-9e, various lc/lp/pb, dictionary sizes, known and unknown sizes, empty and large inputs) with `lzma_decompress` and with `Stream` in 4 KiB chunks, and 319 `.xz` files with `xz_decompress`. I compared the results with `xz -dc` and with lzma-rs 0.3.0. All `.lzma` results match `xz`. For `.xz`, the only differences are the existing known limitations: SHA-256 checks, BCJ/delta filters, and concatenated streams or stream padding. They are identical with and without the patch. The patch changes no result in the corpus. It changes only the corrupted repros above.

I found this by differential testing of lzma-rs against liblzma. The patch and this description were written with an AI assistant (Claude). I checked the repros and the results above against the C reference (liblzma / `xz` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
