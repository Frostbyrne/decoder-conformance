#!/bin/bash
# Check out the upstream commits that were triaged (needed only by the triage/* tools,
# which build against these trees via Cargo path dependencies).
set -eu
cd "$(dirname "$0")"; mkdir -p third_party; cd third_party
get() { [ -d "$1" ] || git clone -q "$2" "$1"; git -C "$1" fetch -q origin; git -C "$1" checkout -q "$3"; echo "$1 @ $3"; }
get lz4_flex                 https://github.com/PSeitz/lz4_flex                  5080e9a
get ruzstd-main              https://github.com/KillingSpark/zstd-rs             881ce5d137ebb8fbded75aea4ff6c23d1e87ff37
get structured-zstd-main     https://github.com/structured-world/structured-zstd c743f3fea3415d0ad7249c7abc747c629bea40fa
get lzma-rs                  https://github.com/gendx/lzma-rs                    1f14478def43b8ea0d27a6b3db88bb307aafd18a
get lzma-rust2               https://github.com/hasenbanck/lzma-rust2            f4b18621254a86a451d6620181e52532b6a088bf
get rust-brotli-decompressor https://github.com/dropbox/rust-brotli-decompressor e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e
get klauspost-compress       https://github.com/klauspost/compress               e4d2d7d6c2ae2df7f91fa78d80c16d3bdfd4226b
get pierrec-lz4              https://github.com/pierrec/lz4                      ef1400d4a4562151776559ee47da90e4c0253135
get lz4                      https://github.com/lz4/lz4                          ebb370ca83af193212df4dcbadcc5d87bc0de2f0
# triage/lz4tool also expects third_party/lz4_flex_patched = lz4_flex main with open PRs #242 #243 #255 #258 merged:
if [ ! -d lz4_flex_patched ]; then
  git -C lz4_flex worktree add -q ../lz4_flex_patched 5080e9a
  for pr in 242 243 255 258; do git -C lz4_flex_patched fetch -q origin pull/$pr/head && git -C lz4_flex_patched -c user.name=x -c user.email=x@x merge -q --no-edit FETCH_HEAD || true; done
fi
