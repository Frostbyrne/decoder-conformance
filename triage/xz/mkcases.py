#!/usr/bin/env python3
"""Craft minimal .xz conformance cases from base_hello.xz (printf 'hello\\n' | xz --check=crc32)."""
import zlib, struct, sys, os
D = os.path.dirname(os.path.abspath(__file__))
b = bytearray(open(os.path.join(D, 'base_hello.xz'), 'rb').read())
assert len(b) == 68
H, IDX, FOOT = 12, 0x30, 0x38   # block header, index, footer offsets
def fix_hdr(x):  x[H+16:H+20] = struct.pack('<I', zlib.crc32(bytes(x[H:H+16])))
def fix_idx(x):  x[IDX+4:IDX+8] = struct.pack('<I', zlib.crc32(bytes(x[IDX:IDX+4])))
def fix_foot(x): x[FOOT:FOOT+4] = struct.pack('<I', zlib.crc32(bytes(x[FOOT+4:FOOT+10])))
def nosizes(x):  # drop optional sizes from block header (keep 20-byte header)
    x[H+1:H+16] = bytes([0x00, 0x21, 0x01, 0x16]) + bytes(11); fix_hdr(x)
cases = {}
c = bytearray(b); c[H+2] = 0x0b; fix_hdr(c); cases['lzma_rust2_xz_hdr_csize_mismatch'] = c          # header says 11, actual 10
c = bytearray(b); c[H+3] = 0x05; fix_hdr(c); cases['lzma_rust2_xz_hdr_usize_mismatch'] = c          # header says 5, actual 6
c = bytearray(b); nosizes(c); c[IDX+3] = 0x05; fix_idx(c); cases['lzma_rust2_xz_index_usize_mismatch'] = c   # index says 5, actual 6
c = bytearray(b); nosizes(c); c[IDX+2] = 0x26; fix_idx(c); cases['lzma_rust2_xz_index_unpadded_mismatch'] = c # index says 38, actual 34
c = bytearray(b); c[FOOT+4] = 0x02; fix_foot(c); cases['lzma_rust2_xz_backward_size_mismatch'] = c   # footer says 12-byte index, actual 8
c = bytearray(b); nosizes(c); cases['valid_control_hello.xz'] = c                             # VALID control
for k, v in cases.items():
    open(os.path.join(D, k + '.bin'), 'wb').write(v)
    print(k)
