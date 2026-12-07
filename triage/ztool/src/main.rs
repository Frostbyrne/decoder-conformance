//! zstd triage tool: run the reference (libzstd) and the pure-Rust decoders (released + git main)
//! on inputs, and minimize a reproducer while preserving the (reference, target) outcome signature.
//!
//! usage:
//!   ztool show <files...>
//!   ztool min <target> <in> <out>     target in: ruzstd ruzstd_main sz sz_main
//!   ztool fuzz <targets,> <iters> <seed> <seed files...>   (same mutator as fuzz/, with main versions)
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};

const LIMIT: u64 = 1 << 26;
type R = Result<Vec<u8>, String>;

fn capped<Rd: Read>(r: Rd) -> R {
    let mut out = Vec::new();
    let mut t = r.take(LIMIT + 1);
    t.read_to_end(&mut out).map_err(|e| format!("{e}"))?;
    if out.len() as u64 > LIMIT {
        return Err("CAP".into());
    }
    Ok(out)
}

fn reference(d: &[u8]) -> R {
    let mut dec = zstd::stream::read::Decoder::with_buffer(d).map_err(|e| e.to_string())?;
    dec.window_log_max(31).map_err(|e| e.to_string())?;
    capped(dec)
}

macro_rules! ruzstd_decode {
    ($krate:ident, $d:expr) => {{
        use $krate::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
        let e = |x: &dyn std::fmt::Debug| format!("{x:?}");
        let mut fd = $krate::decoding::FrameDecoder::new();
        let mut src: &[u8] = $d;
        let mut out = Vec::new();
        loop {
            if src.is_empty() {
                break;
            }
            match fd.reset(&mut src) {
                Ok(()) => {}
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame { length, .. })) => {
                    if (length as usize) > src.len() {
                        return Err("skip past end".into());
                    }
                    src = &src[length as usize..];
                    continue;
                }
                Err(x) => return Err(e(&x)),
            }
            loop {
                fd.decode_blocks(&mut src, $krate::decoding::BlockDecodingStrategy::UptoBytes(1 << 20))
                    .map_err(|x| e(&x))?;
                if let Some(c) = fd.collect() {
                    out.extend(c);
                }
                if out.len() as u64 > LIMIT {
                    return Err("CAP".into());
                }
                if fd.is_finished() {
                    break;
                }
            }
            if let Some(c) = fd.collect() {
                out.extend(c);
            }
        }
        Ok(out)
    }};
}

fn t_ruzstd(d: &[u8]) -> R { ruzstd_decode!(ruzstd, d) }
fn t_ruzstd_main(d: &[u8]) -> R { ruzstd_decode!(ruzstd_main, d) }
/// ruzstd StreamingDecoder (single frame) for comparison of API paths
fn t_ruzstd_stream(d: &[u8]) -> R {
    let s = ruzstd::decoding::StreamingDecoder::new(d).map_err(|x| format!("{x:?}"))?;
    capped(s)
}
fn t_sz(d: &[u8]) -> R { capped(structured_zstd::decoding::StreamingDecoder::new(d)) }
fn t_sz_main(d: &[u8]) -> R { capped(structured_zstd_main::decoding::StreamingDecoder::new(d)) }

fn run(name: &str, d: &[u8]) -> R {
    let f: fn(&[u8]) -> R = match name {
        "ref" => reference,
        "ruzstd" => t_ruzstd,
        "ruzstd_main" => t_ruzstd_main,
        "ruzstd_stream" => t_ruzstd_stream,
        "sz" => t_sz,
        "sz_main" => t_sz_main,
        _ => panic!("unknown target {name}"),
    };
    match catch_unwind(AssertUnwindSafe(|| f(d))) {
        Ok(r) => r,
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(format!("PANIC: {msg}"))
        }
    }
}

fn short(r: &R) -> String {
    match r {
        Ok(v) => format!("Ok({} bytes)", v.len()),
        Err(e) => format!("Err({})", &e[..e.len().min(160)]),
    }
}

/// Outcome class: (ref ok?, ref err text, target class)
fn signature(target: &str, d: &[u8]) -> (String, String) {
    let rf = run("ref", d);
    let tg = run(target, d);
    let rs = match &rf { Ok(_) => "OK".to_string(), Err(e) => e.clone() };
    let ts = match (&rf, &tg) {
        (_, Err(e)) if e.starts_with("PANIC") => format!("PANIC {}", e.split(" at ").next().unwrap_or("").chars().filter(|c| !c.is_ascii_digit()).collect::<String>()),
        (Ok(a), Ok(b)) if a == b => "SAME".into(),
        (Ok(_), Ok(_)) => "MISMATCH".into(),
        (Err(_), Ok(_)) => "ACCEPT".into(),
        (Ok(_), Err(e)) => format!("REJECT {}", e.chars().filter(|c| !c.is_ascii_digit()).take(40).collect::<String>()),
        (Err(_), Err(_)) => "BOTHERR".into(),
    };
    (rs, ts)
}

fn minimize(target: &str, input: &[u8]) -> Vec<u8> {
    let want = signature(target, input);
    eprintln!("signature: {want:?}");
    let ok = |c: &[u8]| !c.is_empty() && signature(target, c) == want;
    let mut cur = input.to_vec();
    // ddmin-style chunk removal
    let mut chunk = cur.len() / 2;
    while chunk >= 1 {
        let mut i = 0;
        let mut progress = false;
        while i < cur.len() {
            let end = (i + chunk).min(cur.len());
            let mut cand = cur[..i].to_vec();
            cand.extend_from_slice(&cur[end..]);
            if ok(&cand) {
                cur = cand;
                progress = true;
            } else {
                i += chunk;
            }
        }
        if !progress {
            chunk /= 2;
        }
    }
    // byte simplification: try zero, then 0xff
    for v in [0u8, 0xff] {
        for i in 0..cur.len() {
            if cur[i] == v { continue; }
            let mut cand = cur.clone();
            cand[i] = v;
            if ok(&cand) { cur = cand; }
        }
    }
    cur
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
        match rng.below(9) {
            0 if len > 0 => { let i = rng.below(len); v[i] ^= 1 << rng.below(8); }
            1 if len > 0 => { let i = rng.below(len); v[i] = rng.next() as u8; }
            2 if len > 0 => { let i = rng.below(len); v[i] = [0, 0xff, 0x7f, 0x80, 1][rng.below(5)]; }
            3 if len > 1 => { let i = rng.below(len); v.truncate(i.max(1)); }
            4 => { let i = rng.below(len + 1); let k = 1 + rng.below(8); for _ in 0..k { v.insert(i, rng.next() as u8); } }
            5 if len > 2 => { let i = rng.below(len); let k = (1 + rng.below(16)).min(len - i); v.drain(i..i + k); }
            6 if !others.is_empty() => { let o = &others[rng.below(others.len())]; v.extend_from_slice(o); }
            7 if len > 0 => { let i = rng.below(len.min(24)); v[i] ^= 1 << rng.below(8); }
            8 if len > 4 => { let i = rng.below(len - 3); let val: u32 = [0, 1, 0xffff_ffff, 0x8000_0000, 0x7fff_ffff, 0x10000, 0x400000][rng.below(7)]; v[i..i + 4].copy_from_slice(&val.to_le_bytes()); }
            _ => {}
        }
    }
    v
}

fn main() {
    std::panic::set_hook(Box::new(|_| {}));
    let a: Vec<String> = std::env::args().collect();
    match a[1].as_str() {
        "show" => {
            for p in &a[2..] {
                let d = std::fs::read(p).unwrap();
                println!("== {p} ({} bytes)", d.len());
                let rf = run("ref", &d);
                println!("  {:14} {}", "ref", short(&rf));
                for t in ["ruzstd", "ruzstd_main", "ruzstd_stream", "sz", "sz_main"] {
                    let r = run(t, &d);
                    let same = match (&rf, &r) { (Ok(x), Ok(y)) => if x == y { " [same]" } else { " [DIFFERENT]" }, _ => "" };
                    println!("  {:14} {}{}", t, short(&r), same);
                }
            }
        }
        "min" => {
            let d = std::fs::read(&a[3]).unwrap();
            let m = minimize(&a[2], &d);
            std::fs::write(&a[4], &m).unwrap();
            eprintln!("{} -> {} bytes", d.len(), m.len());
        }
        "fuzz" => {
            let targets: Vec<String> = a[2].split(',').map(String::from).collect();
            let iters: u64 = a[3].parse().unwrap();
            let seed: u64 = a[4].parse().unwrap();
            let outdir = format!("{}/../zstd/fuzz_finds", env!("CARGO_MANIFEST_DIR"));
            std::fs::create_dir_all(&outdir).unwrap();
            let mut seeds: Vec<Vec<u8>> = Vec::new();
            for p in &a[5..] {
                let b = std::fs::read(p).unwrap();
                if b.len() <= 200_000 { seeds.push(b); }
            }
            let mut rng = Rng(seed | 1);
            let mut seen = std::collections::HashSet::new();
            for it in 0..iters {
                let s = &seeds[rng.below(seeds.len())];
                let inp = mutate(&mut rng, s, &seeds);
                for t in &targets {
                    let t0 = std::time::Instant::now();
                    let sig = signature(t, &inp);
                    let dt = t0.elapsed().as_secs_f64();
                    if (sig.1 == "SAME" || sig.1 == "BOTHERR") && dt < 2.0 { continue; }
                    // skip known-benign classes
                    if sig.0.contains("checksum") && sig.1 == "ACCEPT" { continue; }
                    if sig.1.starts_with("REJECT") && sig.1.contains("indowSize") { continue; }
                    if sig.1.starts_with("REJECT") && sig.1.contains("window_size is too big") { continue; }
                    let key = format!("{t}:{}:{}:{}", sig.0, sig.1, if dt >= 2.0 { "slow" } else { "" });
                    if seen.insert(key.clone()) {
                        let path = format!("{outdir}/{t}-{seed}-{it}.bin");
                        std::fs::write(&path, &inp).unwrap();
                        println!("{key} {dt:.1}s -> {path}");
                    }
                }
            }
            eprintln!("done");
        }
        _ => panic!("bad mode"),
    }
}
