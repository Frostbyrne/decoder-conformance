#!/bin/bash
# Generate reference-encoded streams with many encoder settings.
set -u
cd "$(dirname "$0")"
# Reference encoder versions used for the published results: zstd 1.5.7, lz4 1.10.0, xz 5.8.x, brotli 1.1/1.2
I=inputs; O=corpus
mkdir -p $O/zstd $O/lz4 $O/xz $O/lzma $O/brotli
# dictionary
zstd -q -f --train inputs/sz_* inputs/text_2m inputs/mixed -o dict.zstd --maxdict=16384 2>/dev/null || true
for f in $I/*; do b=$(basename $f)
  for opt in "-1" "-3" "-9" "-19" "--ultra -22" "--fast=5" "-3 --no-check" "-3 --no-content-size" "-19 --long=27" "-3 --long=24" "-5 --format=zstd -B4096" "-1 --single-thread --zstd=wlog=10" "-7 --zstd=wlog=17,clog=16,hlog=16,slog=5,mml=3,tlen=48,strat=6" "-3 --rsyncable" "-4 --zstd=strat=1" "-4 --zstd=strat=9"; do
    tag=$(echo "$opt" | tr -c 'A-Za-z0-9=\n' '_')
    zstd -q -f $opt -c $f > $O/zstd/$b.$tag.zst 2>/dev/null || rm -f $O/zstd/$b.$tag.zst
  done
  # multi-frame concat + skippable frame
  { zstd -q -3 -c $f; printf '\x50\x2a\x4d\x18\x04\x00\x00\x00abcd'; zstd -q -1 -c $f; } > $O/zstd/$b.multiframe.zst
  [ -f dict.zstd ] && zstd -q -f -3 -D dict.zstd -c $f > $O/zstd/$b.dict.zst
  for opt in "-1" "-9" "-12" "--fast" "-BD" "-B4" "-B5" "-B6" "-B7" "--content-size" "--no-frame-crc" "-BX" "--favor-decSpeed -12" "-l"; do
    tag=$(echo "$opt" | tr -c 'A-Za-z0-9=\n' '_')
    lz4 -q -f $opt -c $f > $O/lz4/$b.$tag.lz4 2>/dev/null || rm -f $O/lz4/$b.$tag.lz4
  done
  for opt in "-0" "-6" "-9e" "--check=none" "--check=crc32" "--check=sha256" "--lzma2=preset=6,lc=4,lp=0,pb=0" "--lzma2=preset=1,lc=0,lp=4,pb=4" "--delta=dist=4 --lzma2" "--x86 --lzma2" "-T4 --block-size=100000"; do
    tag=$(echo "$opt" | tr -c 'A-Za-z0-9=\n' '_')
    xz -q -f $opt -c $f > $O/xz/$b.$tag.xz 2>/dev/null || rm -f $O/xz/$b.$tag.xz
  done
  for opt in "-0" "-6" "-9e" "--lzma1=preset=6,lc=4,lp=0,pb=0" "--lzma1=preset=1,lc=0,lp=4,pb=4" "--lzma1=preset=9,dict=4KiB"; do
    tag=$(echo "$opt" | tr -c 'A-Za-z0-9=\n' '_')
    xz -q -f --format=lzma $opt -c $f > $O/lzma/$b.$tag.lzma 2>/dev/null || rm -f $O/lzma/$b.$tag.lzma
  done
  for q in 0 1 5 9 11; do for w in 10 16 24; do
    brotli -f -q $q -w $w -c $f > $O/brotli/$b.q$q.w$w.br 2>/dev/null || rm -f $O/brotli/$b.q$q.w$w.br
  done; done
done
