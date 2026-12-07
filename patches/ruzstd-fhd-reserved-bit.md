**Reject frames whose Frame_Header_Descriptor reserved bit is set**

`read_frame_header` never looks at the reserved bit (bit 3) of the `Frame_Header_Descriptor`. `FrameDescriptor::reserved_flag()` exists but is marked `#[expect(dead_code)]`. Frames with the bit set are decoded as if it were clear. This is the case from #140. That issue is closed, but no fix was linked, and master (881ce5d) still decodes the frame.

Minimal repro (12 bytes: single-segment frame, FCS 3, one raw last block `abc`, FHD `0x28` = Single_Segment_flag | Reserved_bit):

```
28 b5 2f fd 28 03 19 00 00 61 62 63
```

The control frame with FHD `0x20` (`28 b5 2f fd 20 03 19 00 00 61 62 63`) decodes to `abc` everywhere.

| decoder | result |
|---|---|
| `zstd -dc` 1.5.7 / libzstd 1.6.0 | `Unsupported frame parameter` |
| structured-zstd 0.4.4 | `InvalidFrameDescriptor(ReservedBitSet)` |
| ruzstd master (881ce5d) | `Ok("abc")` |
| ruzstd with this patch | `ReadFrameHeaderError(InvalidFrameDescriptor(ReservedBitSet))` |

Spec: `zstd_compression_format.md`, `Frame_Header_Descriptor` / `Reserved_bit` (RFC 8878 §3.1.1.1.1.4): "This bit is reserved for some future feature. Its value _must be zero_. A decoder compliant with this specification version must ensure it is not set. This bit may be used in a future revision, to signal a feature that must be interpreted to decode the frame correctly."

The change:
- `read_frame_header` returns the new `FrameDescriptorError::ReservedBitSet` when the bit is set. It reaches callers as `ReadFrameHeaderError::InvalidFrameDescriptor`, so `FrameDecoder`, `StreamingDecoder` and `decode_all` all reject the frame. `FrameDescriptorError` is `#[non_exhaustive]`, so adding the variant is not a breaking change.
- `#[expect(dead_code)]` is removed from `reserved_flag()`, and the Changelog has a new entry.

Tests:
- New `test_frame_header_rejects_reserved_bit` decodes the control frame, then sets the bit and expects `ReservedBitSet` from both `read_frame_header` and `FrameDecoder::decode_all`. It fails on master and passes with the patch.
- `cargo test` in `ruzstd/` passes (77 unit tests, 7 doc tests).
- I decoded 522 `.zst` files with the patched crate (zstd CLI levels 1-19, `--long`, `--no-check`, `--no-content-size`, multi-frame, skippable frames, dictionary frames) and compared the output with `zstd -dc`. Each file was decoded with two drain patterns, and the output matched in all 1044 runs.

I found this by differential testing of ruzstd against libzstd. The patch and this description were written with an AI assistant (Claude). I checked the repro and the results above against the C reference (libzstd / `zstd` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
