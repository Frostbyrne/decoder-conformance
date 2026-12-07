const fs = require('fs');
const [imp, path, dictPath] = process.argv.slice(2);
const data = new Uint8Array(fs.readFileSync(path));
function out(u8) { fs.writeSync(1, Buffer.from(u8.buffer, u8.byteOffset, u8.byteLength)); }
(async () => {
  try {
    let r;
    switch (imp) {
      case 'fzstd': r = require('fzstd').decompress(data); break;
      case 'fzstd_stream': {
        const fz = require('fzstd'); const chunks = [];
        const s = new fz.Decompress((c) => chunks.push(c));
        for (let i = 0; i < data.length; i += 7919) s.push(data.subarray(i, i + 7919), i + 7919 >= data.length);
        if (data.length === 0) s.push(new Uint8Array(0), true);
        const n = chunks.reduce((a, c) => a + c.length, 0); r = new Uint8Array(n); let o = 0;
        for (const c of chunks) { r.set(c, o); o += c.length; }
        break;
      }
      case 'lz4js': r = require('lz4js').decompress(data); break;
      case 'lzmajs': {
        const lz = require('lzma'); const res = lz.decompress(data);
        if (res === null || res === false) throw new Error('lzma-js returned ' + res);
        r = typeof res === 'string' ? Buffer.from(res, 'utf8') : Uint8Array.from(res.map((b) => b & 255));
        break;
      }
      case 'brotlijs': r = require('brotli').decompress(Buffer.from(data)); if (!r) throw new Error('null'); break;
      default: throw new Error('unknown impl');
    }
    out(r instanceof Uint8Array ? r : new Uint8Array(r));
  } catch (e) {
    process.stderr.write('ERR ' + (e && e.stack ? e.stack.split('\n').slice(0, 3).join(' | ') : e) + '\n');
    process.exit(1);
  }
})();
