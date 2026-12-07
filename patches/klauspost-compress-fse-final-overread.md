# fse: accept a last state update that reads past the stream start

Patch: `klauspost-compress-fse-final-overread.patch` (one commit, branch `fse-final-overread`, based on master e4d2d7d).

## Problem

zstd rejects a valid frame when its Huffman weights are FSE compressed and the last state update of that FSE stream needs more bits than remain. The error is `fse decompress returned: unexpected EOF`. libzstd and `zstd -d` decode the same frame.

The FSE decoder handled only the case where every bit is consumed and the next update needs at least one more. When the last update needs n bits and only k < n remain, `getBitsFast` already shifts in zeros. The final loop then decoded one more symbol from that incomplete state, and `bitReader.close()` returned `io.ErrUnexpectedEOF` because `bitsRead > 64`. `huff0.ReadTable` calls `fse.Decompress` for FSE compressed weights, so the bug affects any zstd literals section or dictionary that uses them. It also affects standalone `fse.Decompress`.

Encoders based on libzstd flush in a way that never produces this case. Other encoders and hand-made streams can produce it, and the format allows it.

## Repro

24-byte frame (single segment, FCS 16, one compressed block, 1-stream literals with FSE compressed weights, 0 sequences):

```
28b52ffd20107d000002c10207e00f20504a4a29ffff0100
```

- `zstd -dc` and libzstd: 16 bytes `0x9f`
- before this change: `fse decompress returned: unexpected EOF` (DecodeAll and Reader, with and without `-tags noasm`)
- after this change: 16 bytes `0x9f`

The weights stream is `e0 0f 20 50 4a 4a 29`: tableLog 5, normalized counts 31 and 1. Its last update (the second state's) needs 5 bits and 4 remain. With the fix it decodes to 159 weights, all 0 except symbols 0, 1, 2 and 157, which are 1. The implied last weight is then 3, which gives symbol 0x9f a 1-bit code.

## Spec

RFC 8878, section 4.2.1.2 (FSE decoding):

> If updating state after decoding a symbol would require more bits than remain in the stream, it is assumed that extra bits are 0. Then, symbols for each of the final states are decoded and the process is complete.

## Comparison with libzstd

`FSE_decompress_usingDTable_generic` (lib/common/fse_decompress.c, checked against zstd dev 539a64c), tail loop:

```c
*op++ = FSE_GETSYMBOL(&state1);
if (BIT_reloadDStream(&bitD)==BIT_DStream_overflow) {
    *op++ = FSE_GETSYMBOL(&state2);
    break;
}
/* the same with state1 and state2 swapped */
```

`BIT_DStream_overflow` means the update just made consumed more bits than the stream holds. libzstd then emits the other state's symbol and stops. It does not emit a symbol for the state whose update overflowed. This change does the same: after each update in the final loop, if `bitsRead > 64` it appends the other state's symbol and returns nil.

Before the main loop, libzstd also rejects a stream whose two initial states do not fit (`BIT_reloadDStream(&bitD)==BIT_DStream_overflow` right after `FSE_initDState`). Go's `getBits` returns 0 without counting the bits once `bitsRead` reaches 64. So when the first initial state used exactly the remaining bits, the second read nothing and nothing flagged it, and such streams were accepted. The change checks up front that the stream holds at least `2*tableLog` bits.

Over-reads elsewhere still fail. The main loop runs only while at least 8 bytes are unread (`br.off >= 8`), so it cannot read past the start. In the final loop, any over-read comes from the update just made, and the check runs after every update.

### Differential check against libzstd

To check the change locally, I compiled lib/common/fse_decompress.c (with entropy_common.c, error_private.c and debug.c) into a small harness that calls `FSE_decompress_wksp_bmi2` (maxLog 12, dst 256). I then compared it with `fse.Decompress` on about 120k inputs. Each input was a valid table header from `fse.Compress` of random data (tableLog 5-8, 200 headers plus the repro header) followed by 1-40 random bytes. This harness is not part of the patch.

| | inputs | disagreements with libzstd |
|---|---|---|
| before the change | 60,141 | 37,060 (Go rejects valid streams) |
| after the change | 60,141 + 60,261 | 0 |

An intermediate version without the up-front length check left 1,528 disagreements: Go accepted short streams that libzstd rejects. The final version has none.

## Changes

(1) fse: accept a last state update that reads past the stream start (9ad108e)

- `fse/decompress.go`: up-front length check for the initial states, and over-read handling after each update in the final loop.
- Tests:
  - `fse/fse_test.go`: `TestDecompressFinalOverread`, a table test with the repro weights, an over-read by the first state, an over-read by the second state, initial states that use exactly all bits, and a stream too short for the initial states. Expected outputs were taken from libzstd.
  - `zstd/decoder_test.go`: `TestDecoderHuffWeightsFinalOverread`, the 24-byte frame through DecodeAll and Reader.
  - Fuzz seeds: the repro was added to `fse/fuzz_test.go` FuzzDecompress, `huff0/fuzz_test.go` FuzzDecompress1x, and `zstd/fuzz_test.go` FuzzDecodeAll and FuzzDecoder. FuzzDecAllNoBMI2 and FuzzNoBMI2Dec reuse those seeds.

Which path the tests take: the FSE decoder is pure Go and has no assembly variant. I planted a `panic` in each new branch in turn. The "first state" case reaches the s1 branch. The repro weights and the zstd frame reach the s2 branch, and so does the "second state" case (checked with a counter). Without the fse change, both new tests fail.

## Tests run

Local machine: linux/amd64 with BMI2, Go 1.26.5. Every command ran at `nice -n 19` with `GOMAXPROCS=1 GOFLAGS=-p=1`. The full `go test ./...` was not run because it takes too long on one core. CI covers the rest.

- `gofmt -l`, `go vet ./...`, `go fix -diff ./...`: clean.
- `go test ./fse ./huff0` with tags `""`, `noasm`, `nounsafe`, `nounsafe,noasm`: ok (28-39 s per set).
- `go test -short ./zstd` with tags `""` (317 s) and `noasm` (290 s): ok.
- Differential decode of a 522-file zstd corpus: levels 1-22, `--ultra`, `--long=24/27`, `--fast`, `--rsyncable`, `--no-check`, `--no-content-size`, multi-frame, small `-B`, custom strategies, and 29 dictionary frames (decoded with `WithDecoderDicts`). Each file went through DecodeAll and the streaming Reader, and was compared by SHA-256 with `zstd -dc`. Result: 522/522 identical, 0 errors.
- Fuzzing: single worker (`-parallel=1`), `-test.fuzzminimizetime=100ms`, and each run longer than CI's 2 min. All passed.
  - `fse/FuzzDecompress`: 3 min, 499k execs.
  - `huff0/FuzzDecompress1x`: 3 min each with tags `""` (194k execs) and `noasm,nounsafe` (172k execs).
  - `zstd/FuzzDecodeAll`: 3 min each with tags `""` (11k execs) and `noasm,nounsafe` (18k execs).
  - `zstd/FuzzDecoder`: 3 min each with tags `""` (31k execs) and `noasm,nounsafe` (28k execs).
  - `zstd/FuzzDecAllNoBMI2` (12k execs) and `zstd/FuzzNoBMI2Dec` (11k execs): 3 min each.

  The zstd fuzzers ran with `-short`. Without it, a single core spends all 3 minutes on baseline coverage of the 9k-entry seed zips: about 3.1-4.1k entries per fuzzer, with no failures. With `-short`, the fuzzers keep their own seeds, including the new one.

  `-asan` was not run. Building the standard library with `-asan` on one core at nice 19 was still compiling after 18 minutes, so I stopped it. The CI `fuzz-zstd-asan` job covers it. `noasm` and `nounsafe` were fuzzed only together, as in the CI matrix.

Note: the fuzzer find this repro was minimized from is a 1-byte change in the tree description of a real 500 kB frame. It still fails after this change, now with `stream underrun` from huff0. The mutated tree does not fit the frame's 4-stream Huffman data. libzstd's fast 4X Huffman decoder checks only the output count, so it outputs different bytes (no checksum in that frame). Its strict path rejects this kind of input. That is a separate, known leniency of libzstd, and this change does not touch it.

## Risk

- Behaviour changes only for streams that end with a state update that reads past the start. Those were rejected before and are now decoded as libzstd decodes them. Streams too short for the two initial states, which were accepted before, are now rejected, as libzstd rejects them. Real encoders always write both initial states.
- The hot main loop is unchanged. The final loop gets two well-predicted compares per iteration. It runs for only a few symbols per stream.

## Disclosure

I prepared this change with an AI assistant (Claude, via Claude Code). I checked the behaviour against libzstd's FSE decoder (differential harness above) and against `zstd -dc` on the corpus.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
