**Require the end-of-stream marker when the unpacked size is unknown**

When an `.lzma` stream has an unknown unpacked size (header size `0xFFFF_FFFF_FFFF_FFFF`, or `UnpackedSize::*(None)` in the options), `DecoderState::process_mode` stops successfully as soon as the input is exhausted with `code == 0` (`rangecoder.is_finished_ok()`), even if no end-of-stream marker was decoded. Truncated input is then reported as success whenever the cut happens at a point where the code register is 0. This is rare for random truncation, but easy to construct, and it happens with zero padding. This contradicts the crate's own `UnpackedSize` docs ("If the bytes are `0xFFFF_FFFF_FFFF_FFFF`, assume that there is an end-of-payload marker in the file").

Minimal repros:

```
no data:   5d 00 00 01 00 ff ff ff ff ff ff ff ff 00 00 00 00 00
           header (unknown size) + the 5 range-coder init bytes, nothing else

truncated: d8 00 00 10 00 ff ff ff ff ff ff ff ff 00 21 1c c6 ff 01 00 00 00 00 00 00
           a fuzzer-found stream cut off after 8 bytes of output ("BsWWW \0\0")
```

| decoder | no data | truncated |
|---|---|---|
| `xz --format=lzma -dc` 5.8.3 / liblzma | `Unexpected end of input` | `Unexpected end of input` (after writing 8 bytes) |
| lzma-rs master (1f14478), `lzma_decompress` and `Stream` | `Ok` (0 bytes) | `Ok` (8 bytes) |
| lzma-rs with this patch | `lzma error: Reached end of input without an end-of-stream marker` | same |

Spec / reference:
- `lzma-file-format.txt` (XZ Utils), §1.1.3 Uncompressed Size: "A special value of 0xFFFF_FFFF_FFFF_FFFF indicates that Uncompressed Size is unknown. End of Payload Marker (*) is used if Uncompressed Size is unknown."
- LZMA SDK `LzmaUtil`: when the header has no size and decoding does not finish with the marker (`LZMA_STATUS_FINISHED_WITH_MARK`), the result is `SZ_ERROR_DATA`. liblzma's `.lzma` decoder reports truncation instead of success: `xz` prints "Unexpected end of input".

The change: in `ProcessingMode::Finish` with an unknown unpacked size, reaching the end of input with `code == 0` is accepted only if the end-of-stream marker has been decoded. The decoder stores the marker in `rep[0]` (`0xFFFF_FFFF`), the same check `process_next_inner` already uses. Otherwise it returns `LzmaError("Reached end of input without an end-of-stream marker")`.

Scope:
- Affected: `lzma_decompress*`, `LzmaDecoder::decompress` (`raw_decoder`), and `Stream::finish` without `allow_incomplete`. These are all calls that claim the stream is complete.
- Not affected: known-size streams (they stop at the size, as before), LZMA2 / `.xz` (always known size per chunk), and `Stream::write` (still `ProcessingMode::Partial`). `Stream` with `allow_incomplete: true` also keeps accepting marker-less input. The new test checks that.
- If marker-less data with an unknown size is used on purpose with the one-shot or raw API (for example LZMA inside containers that omit the marker), it now fails. Such data needs a known size (`UnpackedSize::UseProvided(Some(n))`) or `Stream` with `allow_incomplete`. I think that is the right default, given the docs and the reference behaviour, but I'm calling it out because it is a behaviour change.

Tests:
- New `decompress_unknown_size_without_end_marker` (`tests/lzma.rs`). For both repros, it checks that liblzma rejects them, that `lzma_decompress` and `Stream::finish` (chunk sizes 1 and whole-input) return the new error, and that `Stream` with `allow_incomplete` still succeeds. It fails on master (`Ok`) and passes with the patch.
- `cargo test --features stream,raw_decoder` passes: 39 unit, 17 lzma, 3 lzma2 and 8 xz tests. With default features, the unit, lzma2 and xz tests pass and all test targets build.
- Corpus check: I decoded 174 `.lzma` files with `lzma_decompress` and with `Stream` in 4 KiB chunks, and compared the results with `xz --format=lzma -dc` and with lzma-rs 0.3.0. All of them have an unknown size and therefore an end marker, as `xz --format=lzma` writes them. They cover presets 0-9e, various lc/lp/pb values, dictionary sizes and empty inputs. All 348 results match `xz`. I also decoded 319 `.xz` files: their results are unchanged from 0.3.0. The only differences from `xz` there are the existing SHA-256, BCJ/delta and multi-stream limitations. The patch changes only the two marker-less repros.

I found this by differential testing of lzma-rs against liblzma. The patch and this description were written with an AI assistant (Claude). I checked the repros and the results above against the C reference (liblzma / `xz` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
