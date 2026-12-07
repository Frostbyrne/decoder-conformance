## Read the block checksum after the block data

In the [LZ4 frame format](https://github.com/lz4/lz4/blob/dev/doc/lz4_Frame_format.md#data-blocks) the optional 4-byte block checksum comes *after* the block data. `decompressFrame` skips it *before* the data. As a result, any frame with the block-checksum flag set is decoded from the wrong offset: 4 bytes into the block, with the last 4 bytes of the block then read as the next block size.

`lz4 -BX` produces such frames. Before this change, all 28 `-BX` streams in a reference corpus (sizes from 1 byte to 9 MiB) decoded to wrong output without an error, or threw an unrelated error. After this change, all of them decode byte-for-byte identically to `lz4 -d`.

The fix moves the skip after the block. Verifying the checksum is left as a TODO, as before. The new test uses a 79-byte frame produced by `lz4 -BX`. It fails before this change and passes after it, and all 17 tests pass.

Found by differential testing against the reference `lz4` CLI. The patch and this text were prepared with an AI assistant (Claude) and checked against `lz4` 1.10.0.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
