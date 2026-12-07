#!/usr/bin/env python3
"""Hand-crafted minimal zstd reproducers for triage/zstd.md."""
import os, subprocess
OUT = os.path.join(os.path.dirname(__file__), '..', 'zstd')
MAGIC = bytes.fromhex('28b52ffd')
def bh(last, typ, size): return ((size << 3) | (typ << 1) | last).to_bytes(3, 'little')
def w(name, data):
    open(os.path.join(OUT, name), 'wb').write(data); print(name, data.hex(' '))

# D: Frame_Header_Descriptor reserved bit (bit 3) set. FHD=0x28 (Single_Segment|Reserved), FCS=3, raw last block "abc"
w('ruzstd-fhd-reserved-bit.bin', MAGIC + bytes([0x28, 3]) + bh(1, 0, 3) + b'abc')
# control: same frame with reserved bit clear
w('control-valid-abc.bin', MAGIC + bytes([0x20, 3]) + bh(1, 0, 3) + b'abc')
# E1: declared Frame_Content_Size 5, frame decodes to 3 bytes
w('ruzstd-fcs-short.bin', MAGIC + bytes([0x20, 5]) + bh(1, 0, 3) + b'abc')
# E2: single-segment frame, FCS (=Window_Size) 4, two raw blocks of 3 -> 6 bytes regenerated (> window/segment)
w('ruzstd-fcs-exceeded.bin', MAGIC + bytes([0x20, 4]) + bh(0, 0, 3) + b'abc' + bh(1, 0, 3) + b'def')
# F: single-segment FCS=4 => Block_Maximum_Size 4; 3-byte compressed block whose RLE literals regenerate 6 bytes, 0 sequences
lit = bytes([(6 << 3) | 1]) + b'a'        # RLE_Literals_Block, size_format 0, Regenerated_Size 6
body = lit + b'\x00'                        # Number_of_Sequences = 0
w('ruzstd091-block-max-literals.bin', MAGIC + bytes([0x20, 4]) + bh(1, 2, len(body)) + body)
# F2: same with a normal (non single-segment) 1 KiB window: RLE literals regenerate 2000 bytes (> Block_Maximum_Size 1024)
lit = bytes([(1 << 2) | 1 | ((2000 & 0xF) << 4), 2000 >> 4]) + b'a'   # RLE literals, size_format 1 (12-bit size)
body = lit + b'\x00'
w('ruzstd091-block-max-literals-1k-window.bin', MAGIC + bytes([0x00, 0x00]) + bh(1, 2, len(body)) + body)
# H: valid 1-sequence frame from `zstd -19 --no-check` on b'abcdefgh_abcdefgh_abcdefgh_'; control + Symbol_Compression_Modes reserved bits set
valid = bytes.fromhex('28b52ffd201b850000506162636465666768 5f610100 9c0b12'.replace(' ', ''))
w('control-valid-1seq.bin', valid)
bad = bytearray(valid); assert bad[21] == 0; bad[21] = 0x01   # Symbol_Compression_Modes: LL/OF/ML predefined, Reserved=0b01
w('sz-seq-modes-reserved-bits.bin', bytes(bad))
bad[21] = 0x03
w('sz-seq-modes-reserved-bits-3.bin', bytes(bad))
# checksum: valid frame with Content_Checksum_flag and a wrong checksum (benign: both decoders don't verify by default)
w('checksum-not-verified.bin', MAGIC + bytes([0x24, 3]) + bh(1, 0, 3) + b'abc' + b'\x00\x00\x00\x00')

# J: 4-stream Huffman literals whose per-stream symbol counts differ from (Regenerated_Size+3)/4.
# Table: direct weights, symbol 0 weight 1 (+ inferred symbol 1 weight 1) => 1-bit codes '0'/'1'.
def huf_stream(syms):
    n = len(syms); v = 0
    for s in syms: v = (v << 1) | s
    x = (1 << n) | v
    return x.to_bytes((n + 1 + 7) // 8, 'little')
def huf_block(counts, lits):
    assert sum(counts) == len(lits)
    streams, i = [], 0
    for c in counts: streams.append(huf_stream(lits[i:i+c])); i += c
    tree = bytes([127 + 1, 0x10])
    jump = b''.join(len(s).to_bytes(2, 'little') for s in streams[:3])
    payload = tree + jump + b''.join(streams)
    regen, comp = len(lits), len(payload)
    hdr = (2 | (1 << 2) | (regen << 4) | (comp << 14)).to_bytes(3, 'little')
    body = hdr + payload + b'\x00'          # Number_of_Sequences = 0
    return MAGIC + bytes([0x20, regen]) + bh(1, 2, len(body)) + body
lits = [0,1,1,0, 1,0,0,1, 1,1,0,0, 0,0,1,1]
w('control-valid-huf4.bin', huf_block([4, 4, 4, 4], lits))
w('huf4-stream-counts-shifted.bin', huf_block([5, 3, 4, 4], lits))

# K: offset beyond Window_Size (1 KiB window, 2000 bytes of history, match offset 1500 > Window_Size)
def seq_block_one(offset, ml=4):
    ofv = offset + 3; ofc = ofv.bit_length() - 1; extra = ofv - (1 << ofc)
    assert 3 <= ml <= 34
    mlc = ml - 3
    bits = (1 << ofc) | extra                     # marker + OF extra bits (LL/ML codes carry no extra bits)
    stream = bits.to_bytes((ofc + 1 + 7) // 8, 'little')
    body = b'\x00' + bytes([1, 0x54, 0, ofc, mlc]) + stream   # 0 raw literals; 1 seq; LL/OF/ML RLE modes
    return bh(1, 2, len(body)) + body
# history: RLE block of 1000 'a' then RLE block of 1000 'b' (each <= Block_Maximum_Size = 1 KiB)
pre = MAGIC + bytes([0x00, 0x00]) + bh(0, 1, 1000) + b'a' + bh(0, 1, 1000) + b'b'
w('control-offset-within-window.bin', pre + seq_block_one(1000))
w('ruzstd-offset-beyond-window.bin', pre + seq_block_one(1500))
