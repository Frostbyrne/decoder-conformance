# lz4_flex 0.14.2 frame decoder: differential triage against liblz4 1.10

Target: `lz4_flex::frame::FrameDecoder` (crates.io 0.14.2, default features = safe-decode), read through `Read::take(..).read_to_end()` exactly as `fuzz/src/main.rs` does.
Reference: liblz4 1.10 (`lz4` crate 1.28.1 / lz4-sys 1.11.1) and the `lz4` 1.10.0 CLI (`lz4io.c`, which is the only reference that decodes legacy frames).
Upstream checked: PSeitz/lz4_flex `main` @ `5080e9a` (2026-11-26), cloned to `third_party/lz4_flex`. All 60 issues and 197 PRs read (titles, plus bodies searched for legacy, concatenation, skippable, trailing data, magic, content size, reserved bits, dict).
Frame decoder logic on `main` is **identical** to 0.14.2 (the only diffs are comments, `Debug` impls and an encoder fix), so nothing below is fixed on main. Line numbers are for `main`.

## Tooling added (all under `triage/`)

- `triage/lz4tool/` is a crate with two binaries (it copies `fuzz/.cargo/config.toml`):
  - `lz4tri <files...>` decodes each file with the harness reference (`lz4::Decoder`), a **strict** reference (raw `LZ4F_decompress` loop where input that ends before the frame is complete is an error), lz4_flex 0.14.2 built with `default-features=false, features=["frame","checked-decode"]` (the unsafe block decoder), lz4_flex `main`, and lz4_flex `main` + open PRs #242, #243, #255, #258 merged ("main+PRs", local worktree `third_party/lz4_flex_patched`, branch `triage-patched`; never pushed).
  - `tfuzz fuzz|gen|min` is a triage fuzzer: the strict first-frame oracle against main, main+PRs and the unsafe decoder, with disagreements bucketed. `gen` mode builds **valid** frames with the C encoder: random block size and mode (linked/independent), checksums, content size, and `auto_flush` with random write sizes, which gives many uneven linked blocks to exercise lz4_flex's ext-dict/prefix window code. `min` is a delta-debugging minimizer that keeps the (oracle, target) signature.
- Runs: see the "Fuzzing performed" section. Logs are in `triage/lz4/logs/` and samples in `triage/lz4/finds_run/`.

**Oracle caveat (affects the original harness):** `lz4::Decoder` (lz4-rs) returns `Ok(partial)` when the input ends in the middle of a frame. Several of the harness's "rejects_valid" and "mismatch" results are really truncated inputs (e.g. `lz4_flex-rejects_valid-21-3.bin`: lz4_flex correctly says "failed to fill whole buffer"). The strict oracle in `tfuzz.rs`/`strict.rs` fixes this. It also decodes only the first frame, so it matches the per-frame-EOF design of lz4_flex.

## Summary table

Repro paths without a directory are in `triage/lz4/`. Names starting `lz4_flex-…` are the original harness finds in `fuzz/finds/lz4/`, and `min-…` files are their minimized versions (with the strict oracle). Every repro was re-run on 0.14.2, `main`, and main+PRs (`lz4tri`), and against the `lz4` 1.10.0 CLI.

| id | class | root cause (lz4_flex source) | minimized repro (`triage/lz4/…`) + hex | upstream status | fixed on main? |
|----|-------|------------------------------|----------------------------------------|-----------------|----------------|
| **N1** | **REAL-REJECTS-VALID** (spec-mandated) | Legacy frame end: `read_block` (`src/frame/decompress.rs:231-241, 266-270`) reads the next frame's magic number as a block size, so any frame after a legacy frame gives `BlockTooBig`. The spec says a legacy frame ends at EOF **or at a known magic number**, and `lz4io.c:1777-1781` does this. Known item (2). | `legacy-then-legacy.bin` `02214c1802000000104102214c18020000001041` (CLI → `AA`, lz4_flex → `Err(BlockTooBig)`); `legacy-then-modern.bin` `02214c1802000000104104224d18604082010000804200000000` (CLI → `AB`); full size: `scratch/legleg.lz4`, `scratch/legmod.lz4` | **NEW**: no issue/PR. #243 raises the legacy bound to LZ4_COMPRESSBOUND(8 MiB) = 8421520, but magic numbers (0x184C2102 = 407 M, 0x184D2204) are still above it → still `BlockTooBig` with #243 merged (verified on main+PRs) | no |
| **N2** | **REAL-ACCEPTS-INVALID** (legacy; silent data loss) | Legacy block-size words are parsed with modern-frame semantics by `BlockInfo::read` (`src/frame/header.rs:394-405`): `0` becomes EndMark (the frame silently ends and the rest of the input is ignored), and the high bit means "uncompressed" (raw bytes copied out). Legacy frames have neither: "all blocks are always compressed", and any other value "is interpreted as a block size, and trigger[s] an error if it does not fit". | `legacy-zero-blocksize.bin` `02214c1802000000104100000000020000001042` (CLI: `Error 64 : Decoding Failed`; lz4_flex `Ok("A")`, the `B` block is dropped); `legacy-highbit-raw.bin` `02214c180400008041424344` (CLI rc=1, size word read as an unknown magic; lz4_flex `Ok("ABCD")`) | **NEW** (not covered by #243/#242/#258) | no |
| K1 | REAL-WRONG-OUTPUT (silent truncation) | A compressed block that decodes to 0 bytes (payload `00`) makes `read_block` return 0, and `read`/`read_more` (`decompress.rs:344-349, 363`) treat that as EOF. Everything after it is dropped, and content size/checksum are never checked. | `zero-token-block-drops-data.bin` `04224d186440a701000000000100008041000000004d9a6510` (ref `A`, lz4_flex `Ok("")`); fuzz: `min-accepts_invalid-21-2628.bin`, `min-accepts_invalid-21-28186.bin`, `lz4_flex-mismatch-21-203549.bin` | dup of PR **#258** (open) | no (fixed by #258) |
| K2 | REAL-WRONG-OUTPUT (silent truncation) | Same EOF conflation for an uncompressed block of size 0 (`0x80000000`). | `zero-size-uncompressed-block-drops-data.bin` `04224d186440a7000000800100008041000000004d9a6510` (ref and CLI `A`, lz4_flex `Ok("")`); fuzz: `min-accepts_invalid-21-119.bin` `04224d186440a70000008000000041`, `min-accepts_invalid-21-4362.bin` | dup of PR **#255** and PR **#258** (open). Note: the two PRs conflict. #255 *rejects* `0x80000000` (`InvalidBlockInfo`), but liblz4 and the lz4 CLI accept it as an empty block, so #255 turns this into a REJECTS-VALID. #258 (treat it as empty) matches the reference. | no |
| K3 | REAL-ACCEPTS-INVALID (truncation) | EOF where a block size should be → `Ok(0)` (`decompress.rs:233-235`) | `truncated-before-endmark.bin` `04224d186440a70100008041` (CLI: Error 26; lz4_flex `Ok("A")`) | dup of issue **#246** and PR **#242** | no (fixed by #242) |
| K4 | REAL-ACCEPTS-INVALID | `read_frame_info` returns `Ok(0)` when EOF follows the first 4 bytes (`decompress.rs:121-125`). This happens before the magic number is validated, so **any** 4-byte input (e.g. `AAAA`) decodes to empty output. | `magic-only.bin` `04224d18`; `four-garbage-bytes.bin` `41414141` (CLI: Error 44 "Unrecognized header"; lz4_flex `Ok("")`); harness sample `min-mismatch-21-203549.bin` | dup of PR **#242** (the PR text names the magic-only case; its fix routes this path through `read_exact`, which also covers the garbage-magic variant, verified on main+PRs) | no (fixed by #242) |
| K5 | REAL-REJECTS-VALID | Legacy compressed blocks > 8 MiB (≤ LZ4_COMPRESSBOUND(8 MiB)) are rejected by the `len > max_block_size` check at `decompress.rs:268`. Known item (1). | (needs > 8 MiB incompressible input; repro in the PR #243 tests) | dup of PR **#243** | no (fixed by #243) |
| B1 | BENIGN | Match offset 0 is rejected (`block/decompress_safe.rs:64`, `block/decompress.rs:179`). liblz4 accepts it and outputs stale buffer bytes. The block spec says "the presence of a 0 offset value denotes an invalid (corrupted) block". | `offset-zero.bin` `04224d186040820a0000001041000050424344454600000000` (C → `41 00 00 00 00 42…`); fuzz: `lz4_flex-rejects_valid-21-27161.bin` | already noted as an intended difference in PR #253 | n/a |
| B2 | BENIGN (spec-permitted) | The block decoder does not enforce the end-of-block rules (last 5 bytes are literals, last match ≥ 12 bytes before the end). liblz4 rejects these blocks. The block spec says "a conformant decoder is **allowed** to reject the block", so it is not required to. | `block-short-last-literals.bin` `04224d186040820600000010410100104200000000` (C: decompressionFailed, lz4_flex `AAAAAB`); fuzz: `min-patched-decompfail.bin` (block ends with a 0-literal final token right after a match). Control: a block that ends directly after a match (`block-ends-with-match.bin`) is rejected by both | noted in PR #253 | n/a |
| B3 | BENIGN (reference limitation) | Legacy frame at offset 0: liblz4's LZ4F API has no legacy support (`ERROR_frameType_unknown`). The lz4 CLI decodes it, and so does lz4_flex. | `lz4_flex-accepts_invalid-21-19.bin` `02214c18020000001052` (CLI → `R`, same as lz4_flex) | n/a | n/a |
| B4 | DESIGN (documented, tested) | Concatenated frames: `read` returns `Ok(0)` at each frame's EndMark (`decompress.rs:330-331, 363-364`), so one `read_to_end` yields only the first frame. A second `read_to_end` on the same decoder yields the next frame. This is pinned by the upstream test `tests/tests.rs:633 frame::concatenated`. Trailing garbage after the first frame is not detected by a single `read_to_end`. The rustdoc does not say this. | `scratch/mm.lz4` (two frames; CLI 2048 B, lz4_flex 1024 B) | PR #206 (open) proposes a `MultiFrameDecoder` wrapper; issue #158 (open) | by design |
| B5 | DESIGN (documented) | Skippable frames are not skipped: `FrameInfo::read` returns `Err(Error::SkippableFrame(len))` (`header.rs:303-308`) after consuming the 8-byte header. Per `src/frame/mod.rs:60-62` the caller is expected to skip `len` bytes through `get_mut()` and keep reading. The spec says skippable data "will just be skipped by the decoder", so this is an API/ergonomics gap rather than a decoding bug. The harness hit is also a truncated skippable frame (size 82028, 20 bytes present), which the strict oracle rejects too. | `lz4_flex-rejects_valid-21-247844.bin`; `scratch/msm.lz4` (frame + skippable + frame: first frame OK; the 2nd `read_to_end` → `Err(SkippableFrame)`) | not reported (possible feature request; not a bug) | by design |
| H1 | HARNESS ARTIFACT | `lz4::Decoder` returns `Ok(partial)` on truncated input. lz4_flex correctly errors. | `lz4_flex-rejects_valid-21-3.bin` (block declares 65536 B, 3 present) | n/a | n/a |
| — | (not a difference) | Empty input: lz4_flex `Ok("")`, LZ4F "incomplete". This is a reasonable choice, and PR #242 keeps it deliberately. | — | — | — |

Mapping of the 9 harness finds: 21-119 → K2; 21-19 → B3; 21-2628 → K1; 21-28186 → K1 (content-size check skipped because of K1); 21-4362 → K2; mismatch-21-203549 → K1 (followed by a truncated block that lz4-rs reports as Ok); rejects_valid-21-247844 → B5 + truncated skippable; rejects_valid-21-27161 → B1; rejects_valid-21-3 → H1.

## Fuzzing performed

About 32 core-minutes per kind of run, 3 cores at a time. Seeds: the 377 non-legacy files in `corpus/lz4/`. Inputs whose first frame is legacy or skippable were excluded (B3/B5 are by design). Empty input was also excluded.

| run | iterations | targets | result |
|-----|-----------|---------|--------|
| mutation `fuzz` seeds 111, 222 (2×1200 s) | ~7.8 M | main, main+PRs | main: only K1–K4, B1, B2 buckets. main+PRs: only B1 (OffsetZero), B2 (1 hit, `min-patched-decompfail.bin`), and #255's `InvalidBlockInfo` on `0x80000000` (see K2 note) |
| mutation `fuzz` seeds 444, 555 (2×720 s) | 3.38 M | main, main+PRs, 0.14.2 **unsafe** block decoder (`checked-decode`) | the unsafe decoder had exactly the same bucket counts as main. No panic, no overflow-check or debug-assert failure, no output mismatch |
| valid-stream `gen` seeds 333, 666 (1200 s + 720 s) | >60 k frames in the counted run (the count for the first run was not recorded) | all of the above | **0 disagreements**. The streams were C-encoded with 64K–4M blocks, linked/independent mode, `auto_flush` with random write sizes (uneven linked blocks that cross lz4_flex's ext-dict wrap), and random checksums and content size |

No panics or hangs (>2 s) were seen in any run. The original harness log (`fuzz/logs/lz4.log`, seed 21) has nothing beyond the 9 finds mapped above.

## Detail: NEW real findings

### N1: frames after a legacy frame are rejected (`BlockTooBig`)

Spec (`lz4_Frame_format.md`, "Legacy frame / EndMark"): *"End of legacy frame is implicit only. It must be followed by a standard EOF … Alternatively, if the frame is followed by a valid Frame Magic Number, it is considered completed. This policy makes it possible to concatenate legacy frames."* The reference `lz4io.c` (`LZ4IO_decodeLegacyStream`, lines 1777-1781) ends the legacy stream on any size word > `LZ4_COMPRESSBOUND(8 MiB)` and passes it to `selectDecoder` as the next magic number (`g_magicRead`, line 2352). This matters in practice: legacy format is what `lz4 -l` writes for Linux kernel/initramfs images, and concatenating such streams (`cat a.lz4 b.lz4`) is common. As far as I recall, the kernel's own `unlz4` also skips a legacy magic number in block-size position (not re-checked here).

lz4_flex reads the 4 bytes at `decompress.rs:233` and parses them with `BlockInfo::read`. `0x184C2102` (legacy) and `0x184D2204` (modern) are both "compressed block, size ≫ 8 MiB", so `decompress.rs:268` fails with `BlockTooBig`. Because the error comes out of the same `read_to_end`, the caller loses the **first** frame's output as well. Reproduced on 0.14.2, main, and main+#242+#243+#255+#258.

```
$ lz4 -dc triage/lz4/legacy-then-legacy.bin | xxd -p   ->  4141
lz4_flex 0.14.2 / main / main+PRs                      ->  Err(BlockTooBig)
$ lz4 -dc triage/lz4/legacy-then-modern.bin | xxd -p   ->  4142
lz4_flex                                               ->  Err(BlockTooBig)
```

(The reverse case, modern then legacy, is not supported by the lz4 CLI either: Error 34 `ERROR_frameType_unknown`. lz4_flex returning only the first frame there is not a regression.)

**Suggested fix** (fits with #243 and the existing per-frame-EOF design used by `frame::concatenated`). In `read_block`, handle legacy frames before `BlockInfo::read`:

```rust
let raw = u32::from_le_bytes(buffer);
if frame_info.legacy_frame {
    // LZ4_COMPRESSBOUND(8 MiB); see lz4io.c LZ4IO_decodeLegacyStream
    const LEGACY_MAX_CSIZE: u32 = (8 << 20) + (8 << 20) / 255 + 16;
    if raw > LEGACY_MAX_CSIZE {
        // Not a block size: the legacy frame is complete and `raw` is the next frame's magic number.
        self.pending_magic = Some(raw);
        self.current_frame_info = None;
        return Ok(0);
    }
    // ... decode as BlockInfo::Compressed(raw) (see N2 for raw == 0)
}
```

`read_frame_info` then has to use `self.pending_magic.take()` instead of reading the first 4 bytes, because the reader is a plain `io::Read` and cannot push bytes back. If the pending value is not a known magic number, it should return `WrongMagicNumber`. That matches lz4io, which reports "Stream followed by undecodable data" with exit code 1. Regression tests: the two 20/26-byte files above.

### N2: legacy block-size words are interpreted with modern-frame semantics

`BlockInfo::read` (`header.rs:394-405`) is shared by legacy and modern frames:

- `0x00000000` → `EndMark`. In a legacy frame this silently ends the frame. `read_block`'s EndMark arm (`decompress.rs:313-331`) then returns `Ok(0)`, and a single `read_to_end` returns the data so far as success. Everything after it is dropped. The reference treats it as a 0-byte compressed block, `LZ4_decompress_safe(…, 0, …)` fails, and it reports `Error 64 : Decoding Failed ! Corrupted input detected !`.
- `0x80000000 | n` → `Uncompressed(n)`. n ≤ 8 MiB raw bytes are copied to the output. Legacy frames have no uncompressed blocks ("All blocks are always compressed"), and lz4io sees a value > LZ4_COMPRESSBOUND, so it ends the legacy frame and fails on the unknown "magic number" (rc=1).

```
legacy-zero-blocksize.bin  02214c18 02000000 1041 00000000 02000000 1042
  lz4 CLI : outputs "A", then Error 64 (rc=64)        lz4_flex: Ok("A")   (block "B" silently dropped)
legacy-highbit-raw.bin     02214c18 04000080 41424344
  lz4 CLI : rc=1 (undecodable data)                   lz4_flex: Ok("ABCD")
```

Severity is low (accepts-invalid, legacy only), but the first case is a silent short read on corrupted input, the same kind of problem as #246/#258. No existing issue or PR touches it: #243 changes only the size bound, and #242/#258 change only the EOF handling.

**Suggested fix:** in `read_block`, for `frame_info.legacy_frame`, do not call `BlockInfo::read`. Treat the word as a compressed size (`BlockInfo::Compressed(raw)`). Reject `raw == 0` (for example `Error::InvalidBlockInfo` or a decompression error), and handle `raw > LZ4_COMPRESSBOUND(8 MiB)` as the end of the frame / next magic number as in N1. That one rule covers the high-bit values too, since they are all > 8421520. N1 and N2 are one code change and could go in a single report ("legacy frames: block-size word handling").

## Notes on items that are not new

- K1/K2/K3/K4/K5 are all fixed by open PRs (#258, #255/#258, #242, #242, #243). With those four PRs merged locally (one trivial conflict between #242 and #258 in the `read_block` EOF arm, resolved as "legacy-only EOF shortcut + clear `current_frame_info`"), the strict-oracle fuzzer found no new disagreement classes beyond B1/B2/K2-#255 (see "Fuzzing performed").
- #255 vs #258: the reference accepts `0x80000000` as an empty uncompressed block (`zero-size-uncompressed-block-drops-data.bin` decodes to `A` with the lz4 CLI). #255 would reject it. This is worth knowing if commenting on those PRs.
