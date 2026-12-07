#!/usr/bin/env python3
"""Decode the 4 Huffman literal streams of the first compressed block of a frame (Compressed_Literals_Block,
size_format 2/3), both count-driven (libzstd) and bit-exhaustion-driven (ruzstd), to compare."""
import sys
sys.path.insert(0, __import__('os').path.dirname(__file__))
from huf_weights import weights
d = open(sys.argv[1], 'rb').read()
q = int(sys.argv[2]) if len(sys.argv) > 2 else 12   # literals header offset
b0, b1, b2, b3, b4 = d[q:q+5]
lt = b0 & 3; sf = (b0 >> 2) & 3
if sf == 2:
    regen = (b0 >> 4) | (b1 << 4) | ((b2 & 3) << 12); comp = (b2 >> 2) | (b3 << 6); h = 4
elif sf == 3:
    regen = (b0 >> 4) | (b1 << 4) | ((b2 & 0x3f) << 12); comp = (b2 >> 6) | (b3 << 2) | (b4 << 10); h = 5
else:
    regen = (b0 >> 4) | ((b1 & 0x3f) << 4); comp = (b1 >> 6) | (b2 << 2); h = 3
src = d[q+h:q+h+comp]
hdr = src[0]
al, norm, w = weights(src[:1+hdr])
tot = sum((1 << (x-1)) if x else 0 for x in w); tl = tot.bit_length(); rest = (1 << tl) - tot
w = w + [rest.bit_length()]
bits = [(tl + 1 - x) if x else 0 for x in w]
print(f"regen={regen} comp={comp} tableLog={tl} symbols={[(s, bits[s]) for s in range(len(w)) if w[s]]}")
# canonical code assignment (zstd: by weight ascending -> longer codes first get low ranks; mimic table fill)
table = [None] * (1 << tl)
rank_start = {}; acc = 0
for nb in range(tl, 0, -1):
    rank_start[nb] = acc; acc += sum(1 for b in bits if b == nb) * (1 << (tl - nb))
for s, nb in enumerate(bits):
    if nb:
        for i in range(1 << (tl - nb)): table[rank_start[nb] + i] = (s, nb)
        rank_start[nb] += 1 << (tl - nb)
p = src[1+hdr:]
j1, j2, j3 = (p[0] | p[1] << 8), (p[2] | p[3] << 8), (p[4] | p[5] << 8)
p = p[6:]; streams = [p[:j1], p[j1:j1+j2], p[j1+j2:j1+j2+j3], p[j1+j2+j3:]]
seg = (regen + 3) // 4; counts = [seg, seg, seg, regen - 3*seg]
for i, st in enumerate(streams):
    x = int.from_bytes(st, 'little'); avail = x.bit_length() - 1
    def peek(pos):  # pos = bits consumed; returns tl bits (zero-filled past end)
        sh = avail - pos - tl
        return (x >> sh) & ((1 << tl) - 1) if sh >= 0 else (x << -sh) & ((1 << tl) - 1)
    # count-driven
    pos = 0
    for _ in range(counts[i]): s, nb = table[peek(pos)]; pos += nb
    cd_end = pos
    # bit-driven
    pos = 0; n = 0
    while pos < avail: s, nb = table[peek(pos)]; pos += nb; n += 1
    print(f"stream{i+1}: bytes={len(st)} bits={avail} count-driven: {counts[i]} syms consume {cd_end} bits (exact={cd_end == avail}); bit-driven: {n} syms, ends at {pos}")
