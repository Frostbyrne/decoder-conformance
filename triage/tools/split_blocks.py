#!/usr/bin/env python3
"""split_blocks.py in.zst outprefix : re-frame the first frame's first k blocks as standalone frames
(no FCS, 1 MiB window, last flag set on block k) -> outprefix_k.bin, to localize a failing block."""
import sys
d = open(sys.argv[1], 'rb').read()
fhd = d[4]; ss = (fhd >> 5) & 1; fcsf = fhd >> 6; did = fhd & 3
q = 5 + (0 if ss else 1) + [0, 1, 2, 4][did] + [1 if ss else 0, 2, 4, 8][fcsf]
blocks = []
while True:
    h = int.from_bytes(d[q:q+3], 'little'); t = (h >> 1) & 3; sz = h >> 3
    n = 3 + (1 if t == 1 else sz); blocks.append(bytearray(d[q:q+n])); q += n
    if h & 1: break
for k in range(1, len(blocks) + 1):
    out = bytearray(bytes.fromhex('28b52ffd') + bytes([0x00, 0x50]))
    for i, b in enumerate(blocks[:k]):
        b = bytearray(b); b[0] = (b[0] & ~1) | (1 if i == k - 1 else 0); out += b
    open(f"{sys.argv[2]}_{k}.bin", 'wb').write(out)
print(len(blocks), "blocks")
