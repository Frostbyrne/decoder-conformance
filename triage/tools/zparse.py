#!/usr/bin/env python3
"""Tiny zstd frame/block header dumper for triage."""
import sys
def parse(d):
    p = 0
    while p < len(d):
        if len(d) - p < 4: print(f"@{p}: trailing {d[p:].hex()}"); return
        magic = int.from_bytes(d[p:p+4], 'little')
        if magic & 0xFFFFFFF0 == 0x184D2A50:
            n = int.from_bytes(d[p+4:p+8], 'little'); print(f"@{p}: skippable len={n}"); p += 8 + n; continue
        if magic != 0xFD2FB528: print(f"@{p}: bad magic {magic:08x}"); return
        fhd = d[p+4]; fcsf = fhd >> 6; ss = (fhd >> 5) & 1; unused = (fhd >> 4) & 1; res = (fhd >> 3) & 1; ck = (fhd >> 2) & 1; did = fhd & 3
        q = p + 5
        ws = None
        if not ss:
            wd = d[q]; q += 1; e = wd >> 3; m = wd & 7; wl = 10 + e; ws = (1 << wl) + ((1 << wl) // 8) * m
        q += [0, 1, 2, 4][did]
        fsz = [1 if ss else 0, 2, 4, 8][fcsf]
        fcs = int.from_bytes(d[q:q+fsz], 'little') if fsz else None
        if fsz == 2: fcs += 256
        q += fsz
        if ss: ws = fcs
        print(f"@{p}: frame FHD={fhd:02x} fcs={fcs} single={ss} reserved={res} unused={unused} cksum={ck} did_flag={did} window={ws}")
        while True:
            if q + 3 > len(d): print(f"  @{q}: truncated block header"); return
            h = int.from_bytes(d[q:q+3], 'little'); last = h & 1; t = (h >> 1) & 3; sz = h >> 3
            tn = ['raw', 'rle', 'cmp', 'RESERVED'][t]
            extra = ""
            if t == 2 and q + 3 < len(d):
                b0 = d[q+3]; lt = b0 & 3; sf = (b0 >> 2) & 3
                extra = f" lit_type={['raw','rle','huf','treeless'][lt]} size_fmt={sf}"
            print(f"  @{q}: block last={last} type={tn} size={sz}{extra}")
            q += 3 + (1 if t == 1 else sz)
            if last: break
        if ck: print(f"  @{q}: checksum {d[q:q+4].hex()}"); q += 4
        p = q
for f in sys.argv[1:]:
    print("==", f); parse(open(f, 'rb').read())
