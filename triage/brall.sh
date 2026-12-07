#!/bin/bash
# run every non-Rust brotli impl on each file; print len+sha1 prefix or error
R=.
s() { local o; o=$("$@" 2>&1 ><scratch>); local rc=$?; if [ $rc = 0 ]; then echo "OK len=$(stat -c%s <scratch>) sha=$(sha1sum <<scratch> -c1-10)"; else echo "ERR ${o:0:90}" | tr '\n' ' '; echo; fi; }
for f in "$@"; do
  echo "== $f"
  echo "  go andybalholm : $(s $R/go/dec andybalholm_brotli $f)"
  echo "  js brotli.js   : $(s node $R/js/run.js brotlijs $f)"
  echo "  node zlib      : $(s node $R/triage/brnode.js sync $f)"
  echo "  node zlib lw   : $(s node $R/triage/brnode.js synclw $f)"
done
rm -f <scratch>
