**Reject match offsets larger than Window_Size, independently of how the caller drains output**

`DecodeBuffer::repeat` compares a match offset only with `self.buffer.len()`, which is however many bytes the caller has not drained yet. It never compares the offset with the frame's `Window_Size`. A frame whose sequences reach further back than the window therefore decodes or fails depending on the read pattern:
- `FrameDecoder::decode_all` / `decode_all_to_vec`, or `decode_blocks` with large batches, keep the older bytes in the buffer and accept the frame.
- `StreamingDecoder` drains down to the window after each read. It fails with `NotEnoughBytesInDictionary { got: 0, need: 476 }`, which blames a dictionary that the frame never used.

The misleading error has a second cause: raw and RLE blocks (and matches copied entirely from the dictionary) do not update `DecodeBuffer::total_output_counter`, which `repeat_from_dict` uses to decide whether the dictionary can still be referenced. In the repro, the first 2000 bytes come from RLE blocks, so the counter is still 0 and the out-of-window offset is taken as a dictionary reference.

Minimal repro (25 bytes): `Window_Size` 1 KiB, two RLE blocks (1000 × `a`, 1000 × `b`), then a compressed last block without literals holding one sequence with offset 1500 and match length 4:

```
28 b5 2f fd 00 00 | 42 1f 00 61 | 42 1f 00 62 | 45 00 00 | 00 | 01 54 00 0a 01 | df 05
```

Control (same frame with offset 1000): `… 01 54 00 09 01 | eb 03`. It decodes to 1000 × `a` + 1004 × `b` in every decoder.

| decoder | repro |
|---|---|
| structured-zstd 0.4.4 | `OffsetTooBig { offset: 1500, buf_len: 1024 }` |
| ruzstd master (881ce5d), `FrameDecoder::decode_all` | `Ok` (2004 bytes, the last 4 copied from 1500 bytes back) |
| ruzstd master, `StreamingDecoder` | `NotEnoughBytesInDictionary { got: 0, need: 476 }` |
| ruzstd with this patch, `FrameDecoder::decode_all` | `OffsetBeyondWindow { offset: 1500, window_size: 1024 }` |
| ruzstd with this patch, `StreamingDecoder` | `OffsetTooBig { offset: 1500, buf_len: 1024 }` |
| `zstd -dc` 1.5.7 / libzstd 1.6.0 | `Ok` (2004 bytes), see below |

Spec (`zstd_compression_format.md`, Sequence Execution; RFC 8878 §3.1.1.4): "Note that all offsets leading to previously decoded data must be less than or equal to `Window_Size` defined in `Frame_Header_Descriptor`. In other words, an offset equal to `Window_Size` is valid." Dictionary content is the only exception: "As long as the amount of data decoded from this frame is less than `Window_Size`, sequence commands may specify offsets longer than the total length of decoded output so far to reference back to the dictionary … Once `Window_Size` bytes have been decoded from this frame, the dictionary is dropped".

**This one is debatable, because libzstd accepts the frame.** libzstd's streaming buffer can hold more than one window, and it checks offsets only against the start of the data it holds, not against `Window_Size`. So this patch makes ruzstd stricter than the C reference for such frames. I still think the check belongs in ruzstd:
- ruzstd's memory model keeps only `window_size` bytes once the caller drains (that is what `StreamingDecoder` does). It cannot accept such frames consistently. Today the outcome depends on the caller's read pattern, which is the worse option.
- `StreamingDecoder` already rejects these frames today, with a misleading error. The patch only changes the outcome for callers that had not drained the bytes, and makes the error explicit.
- The libzstd encoder never emits such offsets. Its matches are limited to the window it declares, so valid files are not affected (see the corpus check below).

If you would rather keep the lenient behaviour of `decode_all`, the counter fix below is useful on its own. The window check could then become an opt-in setting on `FrameDecoder`.

The change:
1. `DecodeBuffer::repeat`: an offset that points into data decoded from this frame (`offset <= buffer.len()`) but is larger than `window_size` returns the new `DecodeBufferError::OffsetBeyondWindow { offset, window_size }`. The enum is `#[non_exhaustive]`. Dictionary references (`offset > buffer.len()`) still go through `repeat_from_dict` unchanged.
2. Three paths now add to `total_output_counter`, as `push` and `repeat` already do: `extend_and_fill` (RLE blocks), `extend_from_reader` (raw blocks), and the branch of `repeat_from_dict` that copies a match entirely from the dictionary. As a result, the "dictionary is dropped once `Window_Size` bytes have been decoded" rule in `repeat_from_dict` sees the real output size. The counter has no other user.

Tests:
- New `test_offset_beyond_window_size` decodes the control frame with `FrameDecoder::decode_all` and `StreamingDecoder` and compares the output. It then checks that the repro gives `OffsetBeyondWindow { offset: 1500, window_size: 1024 }` from `decode_all` and an error from `StreamingDecoder`. It fails on master (`decode_all` returns `Ok`) and passes with the patch.
- `cargo test` in `ruzstd/` passes (77 unit tests, 7 doc tests). This includes the decodecorpus files and `dict_tests`.
- I decoded 522 `.zst` files with the patched crate and compared the output with `zstd -dc`. The files cover zstd CLI levels 1-19, `--long=24/27`, `wlog=10`, `--no-check`, `--no-content-size`, multi-frame and skippable frames, and 20+ frames compressed with a trained dictionary. Each file was decoded with two drain patterns (`UptoBytes(1 MiB)` and `UptoBytes(4 KiB)`). The output matched in all 1044 runs.

Note: the companion `Frame_Content_Size` patch contains the same counter hunk and a Changelog line in the same place. Whichever lands second needs a trivial rebase.

I found this by differential testing of ruzstd against libzstd and structured-zstd. The repro is hand-made. The patch and this description were written with an AI assistant (Claude). I checked the repro and the results above against the C reference (libzstd / `zstd` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
