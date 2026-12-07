// Node built-in zlib brotli (libbrotli C) one-shot and streaming decoders.
const fs = require('fs'); const zlib = require('zlib');
const [mode, p] = process.argv.slice(2);
const d = fs.readFileSync(p);
try {
  let r;
  if (mode === 'sync') r = zlib.brotliDecompressSync(d);
  else if (mode === 'synclw') r = zlib.brotliDecompressSync(d, { params: { [zlib.constants.BROTLI_DECODER_PARAM_LARGE_WINDOW]: 1 } });
  fs.writeSync(1, r);
} catch (e) { process.stderr.write('ERR ' + e.code + ' ' + e.message + '\n'); process.exit(1); }
