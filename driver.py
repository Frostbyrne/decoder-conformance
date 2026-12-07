#!/usr/bin/env python3
"""Run every implementation over the reference corpus and compare decoded output to the original input.
Usage: driver.py [impl ...]   -> results/<impl>.json and summary on stdout."""
import json, os, subprocess, sys, hashlib
from concurrent.futures import ThreadPoolExecutor
D = os.path.dirname(os.path.abspath(__file__))
RS = f"{D}/rs/target/release/dec"
IMPLS = {
    # name: (format dirs, argv prefix)
    "ruzstd":        (["zstd"], [RS, "ruzstd"]),
    "ruzstd_multi":  (["zstd"], [RS, "ruzstd_multi"]),
    "structured_zstd": (["zstd"], [RS, "structured_zstd"]),
    "lz4_flex":      (["lz4"], [RS, "lz4_flex"]),
    "lzma_rs_xz":    (["xz"], [RS, "lzma_rs_xz"]),
    "lzma_rs_lzma":  (["lzma"], [RS, "lzma_rs_lzma"]),
    "lzma_rust2_xz": (["xz"], [RS, "lzma_rust2_xz"]),
    "lzma_rust2_lzma": (["lzma"], [RS, "lzma_rust2_lzma"]),
    "brotli_rs":     (["brotli"], [RS, "brotli"]),
}
for line in open(f"{D}/impls_extra.txt") if os.path.exists(f"{D}/impls_extra.txt") else []:
    if line.strip() and not line.startswith("#"):
        name, fmts, *cmd = line.split()
        IMPLS[name] = (fmts.split(","), [c.replace("$D", D) for c in cmd])

def original(fname):
    return open(f"{D}/inputs/{fname.split('.')[0]}", "rb").read()

def expected(fmt, fname):
    o = original(fname)
    if fname.endswith(".multiframe.zst"):
        return o + o
    return o

def one(name, fmt, path):
    fname = os.path.basename(path)
    argv = IMPLS[name][1] + [path]
    if fname.endswith(".dict.zst"):
        argv.append(f"{D}/dict.zstd")
    try:
        p = subprocess.run(argv, capture_output=True, timeout=120)
    except subprocess.TimeoutExpired:
        return fname, "TIMEOUT", ""
    exp = expected(fmt, fname)
    if p.returncode == 0:
        if p.stdout == exp:
            return fname, "OK", ""
        # find first diff
        n = next((i for i, (a, b) in enumerate(zip(p.stdout, exp)) if a != b), min(len(p.stdout), len(exp)))
        return fname, "WRONG", f"got {len(p.stdout)} bytes, want {len(exp)}; first diff @ {n}"
    err = p.stderr.decode(errors="replace").strip().splitlines()
    kind = "PANIC" if (p.returncode == 101 or p.returncode < 0 or "panicked" in p.stderr.decode(errors='replace')) else "ERROR"
    return fname, kind, " | ".join(err[-3:])[:400]

def main():
    names = sys.argv[1:] or list(IMPLS)
    os.makedirs(f"{D}/results", exist_ok=True)
    for name in names:
        fmts, _ = IMPLS[name]
        files = sorted(f"{D}/corpus/{f}/{x}" for f in fmts for x in os.listdir(f"{D}/corpus/{f}"))
        with ThreadPoolExecutor(8) as ex:
            res = list(ex.map(lambda p: one(name, fmts[0], p), files))
        json.dump(res, open(f"{D}/results/{name}.json", "w"), indent=0)
        from collections import Counter
        c = Counter(r[1] for r in res)
        print(f"{name:18s} {dict(c)}")
        for r in res:
            if r[1] != "OK":
                print(f"    {r[1]:7s} {r[0]:45s} {r[2][:200]}")
main()
