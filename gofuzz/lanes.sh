#!/bin/bash
D="$(cd "$(dirname "$0")" && pwd)"
( $D/run.sh zstd 1500 11; $D/run.sh snappy 600 12; $D/run.sh snappyframe 600 13 ) &
( $D/run.sh brotli 1200 21; $D/run.sh lz4 900 22; $D/run.sh lzma 600 23 ) &
( $D/run.sh xz 1200 31; $D/run.sh bzip2 900 32; $D/run.sh lzma 600 33 ) &
wait
echo ALLDONE > $D/logs/ALLDONE
