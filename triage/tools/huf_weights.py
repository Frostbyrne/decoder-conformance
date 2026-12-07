#!/usr/bin/env python3
"""Decode an FSE-compressed Huffman weight description (zstd) the way libzstd does
(FSE_readNCount + FSE_buildDTable + FSE_decompress tail loop + HUF_readStats), printing the weights."""
import sys
sys.path.insert(0, '/tmp')
def readncount(buf, maxsv=255):
    bits = int.from_bytes(buf, 'little'); pos = 0
    rd = lambda n: (bits >> pos) & ((1 << n) - 1)
    al = rd(4) + 5; pos += 4
    remaining = (1 << al) + 1; threshold = 1 << al; nbBits = al + 1; ch = 0; prev0 = False; norm = []
    while remaining > 1 and ch <= maxsv:
        if prev0:
            while True:
                r = rd(2); pos += 2; norm += [0]*r; ch += r
                if r != 3: break
        mx = (2*threshold - 1) - remaining
        low = rd(nbBits - 1) & (threshold - 1)
        if low < mx: count = low; pos += nbBits - 1
        else:
            count = rd(nbBits) & (2*threshold - 1)
            if count >= threshold: count -= mx
            pos += nbBits
        count -= 1; remaining -= abs(count); norm.append(count); ch += 1; prev0 = (count == 0)
        while remaining < threshold: nbBits -= 1; threshold >>= 1
    return al, norm, (pos + 7)//8
def build(al, norm):
    size = 1 << al; mask = size - 1; high = size - 1
    sym = [None]*size; nxt = []
    for s, p in enumerate(norm):
        if p == -1: sym[high] = s; high -= 1; nxt.append(1)
        else: nxt.append(p)
    step = (size >> 1) + (size >> 3) + 3; pos = 0
    for s, p in enumerate(norm):
        for _ in range(max(p, 0)):
            sym[pos] = s; pos = (pos + step) & mask
            while pos > high: pos = (pos + step) & mask
    tab = []
    for u in range(size):
        s = sym[u]; n = nxt[s]; nxt[s] += 1
        nb = al - (n.bit_length() - 1); tab.append((s, nb, (n << nb) - size))
    return tab
class BR:
    def __init__(s, b):
        s.x = int.from_bytes(b, 'little'); s.cur = s.x.bit_length() - 1  # bits available below the marker
    def get(s, n):
        s.cur -= n
        if s.cur >= 0: return (s.x >> s.cur) & ((1 << n) - 1)
        return ((s.x << -s.cur) >> 0) & ((1 << n) - 1) if s.cur > -64 else 0
    def overflow(s): return s.cur < 0
def weights(desc):
    hdr = desc[0]; body = desc[1:1+hdr]
    al, norm, used = readncount(body, 255)
    tab = build(al, norm)
    br = BR(body[used:])
    st1 = br.get(al); st2 = br.get(al); out = []
    def step(st):
        s, nb, base = tab[st]; return s, base + br.get(nb)
    while True:
        s, st1 = step(st1); out.append(s)
        if br.overflow(): out.append(tab[st2][0]); break
        s, st2 = step(st2); out.append(s)
        if br.overflow(): out.append(tab[st1][0]); break
        if len(out) > 253: raise Exception('too many weights')
    return al, norm, out
if __name__ == '__main__':
    for h in sys.argv[1:]:
        al, norm, w = weights(bytes.fromhex(h))
        tot = sum((1 << (x - 1)) if x else 0 for x in w)
        tl = tot.bit_length(); rest = (1 << tl) - tot
        print(f"AL={al} norm={norm} n={len(w)} weights={w} sum={tot} tableLog={tl} rest={rest} pow2={rest & (rest-1) == 0}")
