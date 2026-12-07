//! brotli triage helper: decode one file in several ways and print the outcome of each.
use std::io::Read;
use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState};
use brotli_decompressor::reader::StandardAlloc;
use brotlic::decode::{BrotliDecoderOptions, DecoderInfo};

fn h(v: &[u8]) -> String { let s: String = v.iter().take(32).map(|b| format!("{b:02x}")).collect(); if v.len() > 32 { s + ".." } else { s } }

fn rust_read_to_end(d: &[u8], bs: usize) -> String {
    let mut out = Vec::new();
    let r = brotli_decompressor::Decompressor::new(d, bs).read_to_end(&mut out);
    format!("{:?} out={} {}", r.map_err(|e| e.to_string()), out.len(), h(&out))
}
// call read() repeatedly, recording each return, to show error-once / Ok(0)-after-error
fn rust_read_seq(d: &[u8]) -> String {
    let mut dec = brotli_decompressor::Decompressor::new(d, 4096);
    let mut buf = vec![0u8; 1 << 16];
    let mut log = Vec::new();
    let mut total = 0;
    for _ in 0..6 {
        match dec.read(&mut buf) { Ok(n) => { total += n; log.push(format!("Ok({n})")) } Err(e) => log.push(format!("Err({})", e)) }
    }
    format!("{} total={total}", log.join(","))
}
fn rust_stream(d: &[u8], strict: bool) -> String {
    let a = || StandardAlloc::default();
    let mut s = if strict { BrotliState::new_strict(a(), a(), a()) } else { BrotliState::new(a(), a(), a()) };
    let mut out = vec![0u8; 1 << 26];
    let (mut ai, mut io, mut ao, mut oo, mut tot) = (d.len(), 0usize, out.len(), 0usize, 0usize);
    let r = BrotliDecompressStream(&mut ai, &mut io, d, &mut ao, &mut oo, &mut out, &mut tot, &mut s);
    let rs = match r { BrotliResult::ResultSuccess => "Success".to_string(), BrotliResult::ResultFailure => format!("Failure({:?})", s.error_code), BrotliResult::NeedsMoreInput => "NeedsMoreInput".into(), BrotliResult::NeedsMoreOutput => "NeedsMoreOutput".into() };
    format!("{rs} consumed={io}/{} out={} {}", d.len(), oo, h(&out[..oo]))
}
fn c_stream(d: &[u8], lw: bool) -> String {
    let mut dec = BrotliDecoderOptions::new().large_window_size(lw).build().unwrap();
    let mut out = vec![0u8; 1 << 26];
    match dec.decompress(d, &mut out) {
        Ok(r) => {
            let i = match r.info { DecoderInfo::Finished => "Success", DecoderInfo::NeedsMoreInput => "NeedsMoreInput", DecoderInfo::NeedsMoreOutput => "NeedsMoreOutput" };
            format!("{i} consumed={}/{} out={} {}", r.bytes_read, d.len(), r.bytes_written, h(&out[..r.bytes_written]))
        }
        Err(e) => format!("Err({e})"),
    }
}

#[derive(Debug, PartialEq, Clone)]
enum O { Ok(Vec<u8>, usize), Trunc, Err, Cap }
const CAPN: usize = 1 << 24;
fn c_o(d: &[u8], lw: bool) -> O {
    let mut dec = BrotliDecoderOptions::new().large_window_size(lw).build().unwrap();
    let mut out = vec![0u8; CAPN];
    match dec.decompress(d, &mut out) {
        Ok(r) => match r.info { DecoderInfo::Finished => { out.truncate(r.bytes_written); O::Ok(out, r.bytes_read) }, DecoderInfo::NeedsMoreInput => O::Trunc, DecoderInfo::NeedsMoreOutput => O::Cap },
        Err(_) => O::Err,
    }
}
fn r_o(d: &[u8], strict: bool) -> O {
    let a = || StandardAlloc::default();
    let mut s = if strict { BrotliState::new_strict(a(), a(), a()) } else { BrotliState::new(a(), a(), a()) };
    let mut out = vec![0u8; CAPN];
    let (mut ai, mut io, mut ao, mut oo, mut tot) = (d.len(), 0usize, out.len(), 0usize, 0usize);
    match BrotliDecompressStream(&mut ai, &mut io, d, &mut ao, &mut oo, &mut out, &mut tot, &mut s) {
        BrotliResult::ResultSuccess => { out.truncate(oo); O::Ok(out, io) }
        BrotliResult::ResultFailure => O::Err, BrotliResult::NeedsMoreInput => O::Trunc, BrotliResult::NeedsMoreOutput => O::Cap,
    }
}
fn rd_o(d: &[u8], bs: usize) -> Result<Vec<u8>, ()> {
    let mut out = Vec::new();
    let r = brotli_decompressor::Decompressor::new(d, bs).take(CAPN as u64).read_to_end(&mut out);
    r.map(|_| out).map_err(|_| ())
}
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, n: usize) -> usize { if n == 0 { 0 } else { (self.next() % n as u64) as usize } }
}
fn mutate(rng: &mut Rng, seed: &[u8], others: &[Vec<u8>]) -> Vec<u8> {
    let mut v = seed.to_vec();
    let n = 1 + rng.below(4);
    for _ in 0..n {
        let len = v.len();
        match rng.below(10) {
            0 | 9 if len > 0 => { let i = rng.below(len); v[i] ^= 1 << rng.below(8); }
            1 if len > 0 => { let i = rng.below(len); v[i] = rng.next() as u8; }
            2 if len > 0 => { let i = rng.below(len); v[i] = [0, 0xff, 0x7f, 0x80, 1][rng.below(5)]; }
            3 if len > 1 => { let i = rng.below(len); v.truncate(i.max(1)); }
            4 => { let i = rng.below(len + 1); let k = 1 + rng.below(8); for _ in 0..k { v.insert(i, rng.next() as u8); } }
            5 if len > 2 => { let i = rng.below(len); let k = (1 + rng.below(16)).min(len - i); v.drain(i..i + k); }
            6 if !others.is_empty() && rng.below(4) == 0 => { let o = &others[rng.below(others.len())]; v.extend_from_slice(&o[..o.len().min(64)]); }
            7 if len > 0 => { let i = rng.below(len.min(24)); v[i] ^= 1 << rng.below(8); }
            8 if len > 0 => { let i = len - 1 - rng.below(len.min(8)); v[i] ^= 1 << rng.below(8); } // tail flips (padding/ISLAST)
            _ => {}
        }
    }
    v
}
fn cls(o: &O) -> String { match o { O::Ok(v, c) => format!("Ok({},{c})", v.len()), x => format!("{x:?}") } }
fn fuzz(iters: u64, seed: u64, files: &[String]) {
    let mut seeds = Vec::new();
    for p in files { let b = std::fs::read(p).unwrap(); if b.len() <= 40_000 { seeds.push(b); } }
    std::panic::set_hook(Box::new(|_| {}));
    let mut rng = Rng(seed | 1);
    let mut seen = std::collections::HashSet::new();
    let outdir = "triage/brfinds";
    std::fs::create_dir_all(outdir).unwrap();
    for it in 0..iters {
        let s = &seeds[rng.below(seeds.len())];
        let inp = mutate(&mut rng, s, &seeds);
        let t0 = std::time::Instant::now();
        let res = std::panic::catch_unwind(|| {
            let mut probs: Vec<String> = Vec::new();
            let c_lw = c_o(&inp, true); let r_lw = r_o(&inp, false);
            let c_st = c_o(&inp, false); let r_st = r_o(&inp, true);
            let ok = |o: &O| !matches!(o, O::Cap);
            if ok(&c_lw) && ok(&r_lw) && c_lw != r_lw {
                let k = match (&c_lw, &r_lw) { (O::Ok(a, x), O::Ok(b, y)) if a == b => format!("consumed-diff c{x} r{y}"), (O::Ok(_, _), O::Ok(_, _)) => "output-mismatch".into(), _ => format!("{}/{}", cls(&c_lw).split('(').next().unwrap(), cls(&r_lw).split('(').next().unwrap()) };
                probs.push(format!("LW {k} c={} r={}", cls(&c_lw), cls(&r_lw)));
            }
            if ok(&c_st) && ok(&r_st) && c_st != r_st {
                let k = match (&c_st, &r_st) { (O::Ok(a, x), O::Ok(b, y)) if a == b => format!("consumed-diff c{x} r{y}"), (O::Ok(_, _), O::Ok(_, _)) => "output-mismatch".into(), _ => format!("{}/{}", cls(&c_st).split('(').next().unwrap(), cls(&r_st).split('(').next().unwrap()) };
                probs.push(format!("ST {k} c={} r={}", cls(&c_st), cls(&r_st)));
            }
            if ok(&r_lw) {
                for bs in [4096usize, 1, 7] {
                    let rd = rd_o(&inp, bs);
                    let good = match (&r_lw, &rd) { (O::Ok(a, _), Ok(b)) => a == b, (O::Ok(_, _), Err(_)) => false, (_, Err(_)) => true, (_, Ok(_)) => false };
                    if !good { probs.push(format!("READ bs={bs} stream={} read={:?}", cls(&r_lw), rd.as_ref().map(|v| v.len()))); }
                }
            }
            probs
        });
        let dt = t0.elapsed().as_secs_f64();
        let probs = match res { Ok(p) => p, Err(e) => vec![format!("PANIC {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())] };
        let mut probs = probs; if dt > 3.0 { probs.push(format!("SLOW {dt:.1}s")); }
        for p in probs {
            let key: String = p.chars().filter(|c| !c.is_ascii_digit()).take(70).collect();
            if seen.insert(key) {
                let path = format!("{outdir}/{seed}-{it}.bin");
                std::fs::write(&path, &inp).unwrap();
                println!("{it} {p:.200} -> {path}");
            }
        }
        if it % 50000 == 0 { eprintln!("it {it}"); }
    }
    eprintln!("done");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() > 1 && a[1] == "fuzz" { fuzz(a[2].parse().unwrap(), a[3].parse().unwrap(), &a[4..]); return; }
    for p in std::env::args().skip(1) {
        let d = std::fs::read(&p).unwrap();
        println!("== {p} ({} bytes) {}", d.len(), h(&d));
        println!("  C   stream          : {}", c_stream(&d, false));
        println!("  C   stream largewin : {}", c_stream(&d, true));
        println!("  Rs  stream default  : {}", rust_stream(&d, false));
        println!("  Rs  stream strict   : {}", rust_stream(&d, true));
        println!("  Rs  Read to_end bs=4096: {}", rust_read_to_end(&d, 4096));
        println!("  Rs  Read to_end bs=1   : {}", rust_read_to_end(&d, 1));
        println!("  Rs  Read seq        : {}", rust_read_seq(&d));
        {
            use std::io::Write;
            let mut w = brotli_decompressor::DecompressorWriter::new(Vec::new(), 4096);
            let a = w.write_all(&d).map_err(|e| e.to_string());
            let b = w.close().map_err(|e| e.to_string());
            let c = w.close().map_err(|e| e.to_string());
            println!("  Rs  Writer          : write_all={a:?} close={b:?} close2={c:?} out={}", w.get_ref().len());
        }
    }
}
