#!/usr/bin/env python3
"""Deterministically generate the raw test inputs in ./inputs (seeded; ~18 MB)."""
import os, random
random.seed(1)
d = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'inputs')
os.makedirs(d, exist_ok=True)
def w(n, b): open(f'{d}/{n}', 'wb').write(b)
w('empty', b'')
w('one', b'a')
w('zeros_1m', b'\0' * (1 << 20))
w('rand_64k', random.randbytes(65536))
w('rand_3m', random.randbytes(3 << 20))
words = [bytes(random.choice(b'abcdefghijklmnopqrstuvwxyz') for _ in range(random.randint(1, 9))) for _ in range(3000)]
w('text_2m', b' '.join(random.choice(words) for _ in range(400000))[:2 << 20])
blk = random.randbytes(1 << 20)  # long-range repeats (large windows / long-distance matching)
w('longrep_9m', blk + random.randbytes(6 << 20) + blk + blk[:1 << 20])
parts = []
for i in range(400):
    k = random.randrange(4)
    if k == 0: parts.append(bytes([random.randrange(256)]) * random.randint(1, 5000))
    elif k == 1: parts.append(random.randbytes(random.randint(1, 3000)))
    elif k == 2: parts.append(b' '.join(random.choice(words) for _ in range(random.randint(1, 800))))
    else: parts.append(random.choice(parts) if parts else b'x')
w('mixed', b''.join(parts))
w('periodic', bytes(range(256)) * 4096)
w('bin_lowent', bytes(random.choice([0, 1, 2, 255]) for _ in range(500000)))
for n in [1, 2, 3, 4, 7, 8, 127, 128, 129, 255, 256, 1023, 1024, 65535, 65536, 65537, 131071, 131072, 131073]:
    w(f'sz_{n}', random.randbytes(n // 2) + b'q' * (n - n // 2))
