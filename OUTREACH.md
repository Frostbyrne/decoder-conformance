# Outreach log

One upstream report per confirmed new finding; duplicates get a comment on the existing issue rather than a new one.
Projects whose contribution policy bans AI-written reports are not contacted (lzma-rust2).

| date (UTC) | target | item | URL | status |
|---|---|---|---|---|
| 2026-12-07 | PSeitz/lz4_flex | N1+N2 legacy frame boundaries (patch linked) | https://github.com/PSeitz/lz4_flex/issues/259 | open |
| 2026-12-07 | Benzinga/lz4js | JS1 block checksum offset → wrong output (patch linked) | https://github.com/Benzinga/lz4js/issues/17 | open |
| 2026-12-07 | foliojs/brotli.js | B4 padding bits unchecked | https://github.com/foliojs/brotli.js/issues/65 | open |
| 2026-12-07 | klauspost/compress | G2 zstd FSE final over-read rejects valid frame (patch linked) | https://github.com/klauspost/compress/issues/1386 | open |
| 2026-12-07 | pierrec/lz4 | G3 last-token match-length nibble (patch linked) | https://github.com/pierrec/lz4/issues/328 | open |
| 2026-12-07 | KillingSpark/zstd-rs | Z2+Z3+Z6 (patches linked) | https://github.com/KillingSpark/zstd-rs/issues/141 | open |
| 2026-12-07 | KillingSpark/zstd-rs | Z1: comment on closed-but-unfixed #140 (patch linked) | https://github.com/KillingSpark/zstd-rs/issues/140#issuecomment-7475360704 | comment |
| 2026-12-07 | structured-world/structured-zstd | Z5 seq modes reserved bits (patch linked) | https://github.com/structured-world/structured-zstd/issues/722 | open |
| 2026-12-07 | gendx/lzma-rs | L2+L3 (patches linked) | https://github.com/gendx/lzma-rs/issues/124 | open |
| 2026-12-07 | dropbox/rust-brotli-decompressor | B2 sticky I/O errors (patch linked) | https://github.com/dropbox/rust-brotli-decompressor/issues/106 | open |

Not contacted:
- hasenbanck/lzma-rust2 (R1–R5): CONTRIBUTING.md says AI-written issues/PRs will be closed. Findings and repros are public in this repo.
- Duplicates already tracked upstream (see README): no new reports filed.
| 2026-12-07 | klauspost/compress | G2: maintainer confirmed and invited a PR → PR opened | https://github.com/klauspost/compress/pull/1387 | open |
| 2026-12-07 | KillingSpark/zstd-rs | Z1: #140 reopened by its author; fix PR #142 by them (our patch superseded) | https://github.com/KillingSpark/zstd-rs/pull/142 | upstream fixing |
| 2026-12-12 | pierrec/lz4 | G3: FIXED by the maintainer's PR #332 (merged 115a936); #328 closed as completed. Verified: the minimized frame decodes to the 32 expected bytes at 115a936; v4.1.35 rejects it. Thanked once. | https://github.com/pierrec/lz4/pull/332 | fixed |
