**Reject frames whose decoded size differs from Frame_Content_Size**

When a frame header contains `Frame_Content_Size`, ruzstd never compares it with the number of bytes the frame actually decodes to. A frame that declares more bytes than its blocks produce is returned truncated, with no error. A frame that produces more bytes than declared is returned with the extra bytes. ruzstd does not verify the content checksum by default (that is left to the caller), so typical `FrameDecoder` / `StreamingDecoder` users do not notice the truncation.

Minimal repros (single-segment frames with raw blocks):

```
short:    28 b5 2f fd 20 05 | 19 00 00 61 62 63
          FCS 5, one last raw block "abc"

exceeded: 28 b5 2f fd 20 04 | 18 00 00 61 62 63 | 19 00 00 64 65 66
          FCS 4 (= Window_Size), raw blocks "abc" and "def" (last)
```

Control: `28 b5 2f fd 20 03 19 00 00 61 62 63` (FCS 3, "abc") decodes to `abc` everywhere.

| decoder | short | exceeded |
|---|---|---|
| `zstd -dc` 1.5.7 / libzstd 1.6.0 | `Data corruption detected` | `Data corruption detected` |
| structured-zstd 0.4.4 | `Frame content size mismatch … declared 5 bytes, blocks summed to 3` | `… declared 4, … 6` |
| ruzstd master (881ce5d), `decode_all` and `StreamingDecoder` | `Ok("abc")` | `Ok("abcdef")` |
| ruzstd with this patch | `ContentSizeMismatch { declared: 5, decoded: 3 }` | `ContentSizeMismatch { declared: 4, decoded: 6 }` |

Spec (`zstd_compression_format.md` / RFC 8878 §3.1.1.1.4): `Frame_Content_Size` "is the original (uncompressed) size". The document does not literally say that a mismatch is corruption, so this is the weakest of my zstd findings. However:
- For single-segment frames, `Window_Size` is `Frame_Content_Size`, and "data must be regenerated within a single continuous memory segment … the decoder must allocate a memory segment of size equal or larger than `Frame_Content_Size`". A decoder that allocates exactly that cannot hold the "exceeded" frame.
- The reference decoder treats any mismatch as corruption. At the end of every frame with a known content size, libzstd 1.6.0 (`lib/decompress/zstd_decompress.c`) requires the decoded size to equal `frameContentSize`, on both the one-shot path (`ZSTD_decompressFrame`) and the streaming path (`ZSTD_decompressContinue`). Otherwise it returns `corruption_detected`. structured-zstd does the same.

The change gives the same accept/reject result as libzstd and keeps the check narrow:
- It runs only when the header has a `Frame_Content_Size` field (`Frame_Content_Size_flag != 0`, or `Single_Segment_flag` set). Frames written with `--no-content-size` are unaffected.
- After the last block, it is an error if the sizes differ. The error is the new `FrameDecoderError::ContentSizeMismatch { declared, decoded }`, and the enum is `#[non_exhaustive]`. The decoded size also may not exceed the declared size after any earlier block. This check runs in both `decode_blocks` and `decode_from_to`. It accepts and rejects exactly the same frames as the end-of-frame check, because output only grows. It just fails earlier, so a lying frame cannot grow the buffer far past what its header announced.
- The decoded size comes from `DecodeBuffer::total_output_counter`, exposed through a new `total_output()` accessor. Until now, three paths did not update this counter: raw blocks (`extend_from_reader`), RLE blocks (`extend_and_fill`), and matches copied entirely from the dictionary (the second branch of `repeat_from_dict`). They now do, as `push` and `repeat` already did. Without the last one, `dict_tests` and two dictionary-compressed corpus files fail the new check. The counter's only other user is the "dictionary is dropped after `Window_Size` bytes" check in `repeat_from_dict`, which now sees the true output size. The companion `Window_Size` offset patch contains the same counter hunks. Whichever lands second needs a trivial rebase.

I kept this always-on rather than opt-in because the C reference and structured-zstd both reject these frames. If you would rather keep the old behaviour by default, the check is a single call site in each of the two block loops and could easily sit behind a `FrameDecoder` setting.

Tests:
- New `test_frame_content_size_must_match_decoded_size`. It decodes a frame without FCS and the FCS-3 control with `decode_all` and `StreamingDecoder`. It then expects `ContentSizeMismatch` for both repros from `decode_all`, and an error from `StreamingDecoder`. It fails on master (`Ok("abc")`) and passes with the patch.
- `cargo test` in `ruzstd/` passes (77 unit tests, 7 doc tests). This includes the encoder round-trip tests, whose frames carry an FCS, and the decodecorpus files.
- I decoded 522 `.zst` files with the patched crate and compared the output with `zstd -dc`. The files cover CLI levels 1-19 with and without `--no-content-size`, `--long`, multi-frame and skippable frames, and dictionary frames. Each file was decoded with two drain patterns, and the output matched in all 1044 runs.

I found this by differential testing of ruzstd against libzstd. The patch and this description were written with an AI assistant (Claude). I checked the repros and the results above against the C reference (libzstd / `zstd` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
