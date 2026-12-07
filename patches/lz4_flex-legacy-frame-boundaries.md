`FrameDecoder` parses legacy-frame block sizes with the modern-frame rules. Legacy frames have no EndMark and no uncompressed blocks. The [frame format](https://github.com/lz4/lz4/blob/dev/doc/lz4_Frame_format.md#legacy-frame) says a legacy frame ends at EOF or when a known magic number appears where a block size should be. `lz4io.c` handles this by treating any value above `LZ4_COMPRESSBOUND(8 MiB)` as the next frame's magic number.

Behaviour on current `main` (5080e9a). The reference column is the `lz4` 1.10.0 CLI:

| input (hex) | `lz4 -dc` | lz4_flex |
|---|---|---|
| legacy + legacy: `02214c18 02000000 1041 02214c18 02000000 1041` | `AA` | `Err(BlockTooBig)` |
| legacy + modern: `02214c18 02000000 1041 04224d18604082 01000080 42 00000000` | `AB` | `Err(BlockTooBig)` |
| block size 0: `02214c18 02000000 1041 00000000 02000000 1042` | error (Decoding Failed) | `Ok("A")`, the second block is dropped |
| high bit set: `02214c18 04000080 41424344` | error | `Ok("ABCD")`, copied as an "uncompressed block" |

The first two also happen with real files, e.g. `cat a.lz4 b.lz4` of two `lz4 -l` outputs.

The change:
- In a legacy frame, a size above `LZ4_COMPRESSBOUND(8 MiB)` (8421520) ends the frame. Its 4 bytes are kept and used as the magic number when the next frame is read. This follows the existing one-frame-per-`read_to_end` behaviour of modern frames (see the `concatenated` test).
- A size of 0 is an error (`InvalidBlockInfo`).
- Every other size is a compressed block. The existing 8 MiB check is left as is: raising it to the compress bound is #243, and this change composes with that PR.

The tests cover all four cases. Each of them fails on `main`. `cargo test --release` passes with default features and with `--no-default-features --features frame,checked-decode`.

I found this by differential testing of lz4_flex against liblz4 and the `lz4` CLI. The patch and this description were written with an AI assistant (Claude). I checked the repros above against the `lz4` CLI.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

