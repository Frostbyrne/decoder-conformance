# lz4block: ignore the match length of the last token

Patch: `pierrec-lz4-last-token-matchlen.patch` (one commit, branch `ignore-last-token-matchlen`, based on v4 ef1400d).

## Problem

The block decoders reject a block whose last token has only literals and non-zero low 4 bits. They return `lz4: invalid source or destination buffer too short` from `UncompressBlock` and from the frame Reader. liblz4 and `lz4 -d` decode such blocks, and the block format says decoders must ignore those bits.

This affects all four decoders. `decodeBlockGo` breaks only when `si == len(src) && mLen == 0`. The amd64, arm64 and arm assembly check that the length register is zero at the shared `end` label.

Severity is low, because compliant encoders write 0. But the spec says explicitly that "decoders ignore them".

## Repro

29-byte frame: `lz4 -c` of `abcd`×8, with the last token changed from `0x50` to `0x5f`. The frame has no content checksum.

```
04224d186040820e0000004f616263640400045f646162636400000000
```

The block alone is `4f616263640400045f6461626364`.

- `lz4 -d` and liblz4 `LZ4_decompress_safe`: `abcd`×8
- before this change: `lz4: invalid source or destination buffer too short`, from both the amd64 assembly and `-tags noasm`
- after this change: `abcd`×8

## Spec

lz4_Block_format.md, "End of block conditions":

> The last sequence contains only literals. The block ends right after the literals (no `offset` field). [...] The low 4 bits of its `token` (the `matchlength` field) are unused: encoders should set them to 0, and decoders ignore them.

## Changes

(1) lz4block: ignore the match length of the last token (b91ddc4)

- `internal/lz4block/decode_go.go`: break when the literals end exactly at the end of `src`, whatever the match length nibble. Read `mLen` after that check.
- `internal/lz4block/_gen/amd64.go` and `_gen/arm64.go`: remove the "remaining length must be zero" check at `end` (`TESTQ CX, CX; JNE err_corrupt` and `CBNZ len, corrupt`). Regenerated `decode_amd64.s` and `decode_arm64.s` with `go generate ./internal/lz4block`. Before the edit, regenerating reproduced the committed files byte for byte.
- `internal/lz4block/decode_arm.s` (hand-written): remove `CMP $0, len; BNE corrupt` at `end`.
- Tests:
  - `internal/lz4block/decode_test.go`: five new `TestBlockDecode` cases. They cover a short last literal run, a last literal run with an extended length (token `0xff`), a last token after a match, a last token with no literals after a match, and a block that is only the token `0x01`. `TestBlockDecode` now copies `src` into a `guardedTail` buffer and decodes into a `guardedTail` dst, so reads past either end fault. It runs each case through both `decodeBlock` and `decodeBlockGo`.
  - `internal/lz4block/decode_test.go`: `TestDecodeBlockInvalid/no_space_for_offset` used `"\x01"`. That block is exactly the case the spec says to accept (no literals, match length nibble 1), and liblz4 decodes it to 0 bytes. It now uses `"\x01\x00"`, a sequence with only one byte of offset, which still tests what the name says.
  - `reader_test.go`: `TestLastTokenMatchLen` decodes the repro frame through `Reader`, and its block through `lz4.UncompressBlock`.
  - Fuzz seeds: the block was added to `FuzzDecodeBlockDifferential` (`internal/lz4block/fuzz_test.go`), and the frame to `FuzzReader` (`fuzz_test.go`).

### Why this adds no out-of-bounds access

The removed checks read only a register. They did not guard any load or store.

- Go: when `si == len(src)` the loop breaks before reading the offset, which is what it already did for `mLen == 0`. When `si > len(src)` it still returns an error, but that cannot happen, because the literal copy slices `src[si:si+lLen]` and a panic there is recovered as an error.
- amd64: two paths reach `end`.
  1. `finish_lit_copy`, after `CMPQ SI, R9; JAE end`. `copy_literal` has already checked `SI+CX <= R9`, so here `SI == R9`. The offset load (`MOVWQZX -2(SI)`) comes after that branch and is never reached.
  2. Falling through `loopcheck` after a match. Every jump to `loopcheck` sets CX to 0 just before it: `XORL CX, CX`, a `DECQ CX`/`JNZ` loop that runs down to 0, or `TESTQ CX, CX; JZ`. So the removed `TESTQ` could fail only on path 1. The shortcut path never handles the last sequence. It requires `SI < R9-17` and at most 14 literals, so its literals cannot reach the end of `src`.

  At `end` the code only computes `DI - R11` and returns.
- arm64: `copyLiteralDone` branches to `end` on `src == srcend` before reading the offset. Every way into `copyMatchDone` has `len == 0`: `CBZ len`, `MOVD $0, len`, or a `SUBS`/`BNE`/`BEQ` loop.
- arm: the same structure. `copyLiteralDone` branches to `end` before reading the offset, and each way into `copyMatchDone` has `len == 0` (`CMP $0, len; BEQ`, `ADD.S $4, len; BEQ`, or a `SUB.S`/`BNE` loop).

Proof of the asm path: I put back only the old `decode_amd64.s` and kept the Go fix. All five new `TestBlockDecode` cases then failed for `decodeBlock` (returned -1), and `TestLastTokenMatchLen` failed. I then put back only the old `decode_go.go` and kept the asm fix. All five cases failed for `decodeBlockGo` (returned -2), and they also failed in the `-tags noasm` build. In that state `TestLastTokenMatchLen` passed in the default build, which shows the root package test runs the amd64 assembly.

## Tests run

Local machine: linux/amd64, Go 1.26.5. Every command ran at `nice -n 19` with `GOMAXPROCS=1 GOFLAGS=-p=1`.

- `gofmt -l`: clean.
- `go vet ./...` (amd64, and with `-tags noasm`), `GOARCH=arm64 go vet ./...` and `GOARCH=arm go vet ./...`, with a fresh `GOCACHE`: clean.
- `go fix -diff ./...` reports a change in `options.go`. That change is already on v4 without this patch, and the patch does not touch the file.
- `go generate ./internal/lz4block` leaves the tree clean.
- `go test ./...`: ok, default (about 4.9 min in total) and `-tags noasm` (about 5 min).
- `GOOS=linux GOARCH=arm64 go test -c ./internal/lz4block` and `GOARCH=arm GOARM=7 go test -c ./internal/lz4block` build. **The arm64 and arm assembly was not executed**: there is no qemu-user on this machine. CI on ubuntu-24.04-arm will run arm64. The arm change is a two-instruction deletion with the same structure as arm64.
- Fuzzing: single worker, `-test.fuzzminimizetime=100ms`, longer than CI's 20 s.
  - `FuzzDecodeBlockDifferential` (assembly vs `decodeBlockGo`): 2 min, 265k execs, ok.
  - `FuzzDecodeBlockDifferential` with `noasm`: 2 min, 286k execs, ok.
  - `FuzzBlockRoundTrip`: 2 min each, 9k execs (default) and 20k execs (`noasm`), ok.
  - `FuzzCompressBlockDst` (38k execs) and `FuzzCompressorCCompat` (90k execs): 1 min each, ok.
  - `FuzzReader`: 2 min each, 167k execs (default) and 143k execs (`noasm`), ok.
  - `FuzzFrameRoundTrip`: stopped after 106 s (default) with "fuzzing process hung or terminated unexpectedly". This is not caused by this change, and the input is not a decoder failure:
    - The input is `[]byte(";8\xbaY"), uint16(4334), uint16(0), []byte("`\xc7")`. Those flags select 2 MiB of data, Level9 (HC), 1 MiB blocks and concurrency 4.
    - It passes as a plain test in about 5 s, and repeated runs (8× default, 8× `noasm`) also pass.
    - Under coverage instrumentation on one niced core it takes longer than the fuzz engine's hang limit.
    - The unpatched v4 (ef1400d) fails the same way with this seed.

    The stray corpus file was not committed.
- liblz4 1.10.0 (`LZ4_decompress_safe`) cross-check:
  - The repro block decodes to `abcd`×8.
  - `"\x5fabcde"` decodes to `abcde`.
  - `"\xff\x01" + "A"×16` decodes to `A`×16.
  - `"\x01"` decodes to 0 bytes.
  - `"\x01\x00"` is rejected.

  The two new cases that end in a match within the last 12 bytes (`last_token_match_len_after_match` and `..._no_literals`) are rejected by liblz4 whatever the nibble. That comes from liblz4's end-of-block rules, which the spec says a decoder "is allowed to" enforce. This package already accepts such blocks with a zero nibble (see the existing `repeat_match_len` case), so the tests keep its behaviour.

## Risk

- The amd64 assembly loses two instructions at `end`, right after `loopcheck`. `loopcheck` and everything before it, including the hot loops, keep their addresses. The error stubs and out-of-line long-copy blocks after `end` move up a few bytes until the `PCALIGN $64` before `copy_match_stream64_avx2`. I did not benchmark this change. Following the placement note in AGENTS.md, a maintainer may want an A/B on long-match data.
- Behaviour changes only for blocks whose last token has non-zero low bits. Those were rejected before and are now accepted, as liblz4 accepts them. All other error paths are unchanged.

## Disclosure

I prepared this change with an AI assistant (Claude, via Claude Code). I checked the behaviour against liblz4 1.10.0 and `lz4 -d`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
