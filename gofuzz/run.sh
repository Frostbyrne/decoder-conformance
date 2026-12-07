#!/bin/bash
# usage: run.sh <fmt> <seconds> <seed> ; restarts after crashes/hangs until the time budget is spent
D="$(cd "$(dirname "$0")" && pwd)"
fmt=$1; budget=$2; seed=$3
case $fmt in
  zstd|lz4|xz|lzma|brotli) S=$(find $D/../corpus/$fmt -type f -size -200k ! -name '*.dict.zst' | sort);;
  *) S=$(ls $D/seeds/$fmt/*);;
esac
end=$(( $(date +%s) + budget ))
mkdir -p $D/raw $D/logs
while :; do
  left=$(( end - $(date +%s) )); [ $left -le 5 ] && break
  ulimit -v 8000000
  GOMAXPROCS=1 $D/gofuzz fuzz $fmt $left $seed $S >> $D/logs/$fmt.log 2>> $D/logs/$fmt.err
  rc=$?
  if [ $rc -ne 0 ] && [ $rc -ne 3 ]; then
    cur=$D/raw/cur-$fmt-$seed.bin
    [ -f $cur ] && cp $cur $D/raw/$fmt/crash-rc$rc-$seed.bin && echo "CRASH rc=$rc seed=$seed -> $D/raw/$fmt/crash-rc$rc-$seed.bin" >> $D/logs/$fmt.log
  fi
  seed=$((seed + 1000))
done
