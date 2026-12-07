//! Triage fuzzer: strict first-frame C oracle (LZ4F_decompress, truncation = error) vs
//! lz4_flex main and lz4_flex main+known-PRs (#242,#243,#255,#258). Buckets disagreements.
//! modes: fuzz <iters> <seed> <seedfiles...> | gen <iters> <seed>
use std::collections::HashMap;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use lz4::liblz4::*;

const LIMIT: usize = 1 << 26;
type R = Result<Vec<u8>, String>;

fn capped<Rd: Read>(r: Rd) -> R {
    let mut out = Vec::new();
    let mut t = r.take(LIMIT as u64 + 1);
    t.read_to_end(&mut out).map_err(|e| format!("{e}"))?;
    if out.len() > LIMIT { return Err("CAP".into()); }
    Ok(out)
}

pub fn strict_ref(d: &[u8]) -> R {
    unsafe {
        let mut ctx = LZ4FDecompressionContext(std::ptr::null_mut());
        LZ4F_createDecompressionContext(&mut ctx, 100);
        let mut out = Vec::new();
        let mut buf = vec![0u8; 1 << 16];
        let mut pos = 0usize;
        let res = loop {
            let mut dst = buf.len();
            let mut src = d.len() - pos;
            let r = LZ4F_decompress(ctx, buf.as_mut_ptr(), &mut dst, d[pos..].as_ptr(), &mut src, std::ptr::null());
            if LZ4F_isError(r) != 0 {
                let n = std::ffi::CStr::from_ptr(LZ4F_getErrorName(r)).to_string_lossy().into_owned();
                break Err(n);
            }
            pos += src;
            out.extend_from_slice(&buf[..dst]);
            if out.len() > LIMIT { break Err("CAP".into()); }
            if r == 0 { break Ok(out); }
            if pos == d.len() && dst == 0 && src == 0 { break Err("TRUNCATED".into()); }
        };
        LZ4F_freeDecompressionContext(ctx);
        res
    }
}

fn flex_main(d: &[u8]) -> R { capped(lz4_flex_main::frame::FrameDecoder::new(d)) }
fn flex_patched(d: &[u8]) -> R { capped(lz4_flex_patched::frame::FrameDecoder::new(d)) }
fn flex_rel(d: &[u8]) -> R { capped(lz4_flex::frame::FrameDecoder::new(d)) }

fn guard(f: impl FnOnce() -> R) -> R {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let m = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
        Err(format!("PANIC {m}"))
    })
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
            0 if len > 0 => { let i = rng.below(len); v[i] ^= 1 << rng.below(8); }
            1 if len > 0 => { let i = rng.below(len); v[i] = rng.next() as u8; }
            2 if len > 0 => { let i = rng.below(len); v[i] = [0, 0xff, 0x7f, 0x80, 1][rng.below(5)]; }
            3 if len > 1 => { let i = rng.below(len); v.truncate(i.max(1)); }
            4 => { let i = rng.below(len + 1); let k = 1 + rng.below(8); for _ in 0..k { v.insert(i, rng.next() as u8); } }
            5 if len > 2 => { let i = rng.below(len); let k = (1 + rng.below(16)).min(len - i); v.drain(i..i + k); }
            6 if !others.is_empty() => { let o = &others[rng.below(others.len())]; v.extend_from_slice(o); }
            7 if len > 0 => { let i = rng.below(len.min(24)); v[i] ^= 1 << rng.below(8); }
            8 if len > 4 => { let i = rng.below(len - 3); let val: u32 = [0, 1, 0xffff_ffff, 0x8000_0000, 0x7fff_ffff, 0x10000, 0x400000, 0x8000_0001, 0x40000][rng.below(9)];
                v[i..i + 4].copy_from_slice(&val.to_le_bytes()); }
            9 if len > 16 => { // splice a chunk from another seed at a random point
                let o = &others[rng.below(others.len())]; if o.len() > 8 { let a = rng.below(o.len()); let b = (a + 1 + rng.below(64)).min(o.len());
                let i = rng.below(len); v.splice(i..i, o[a..b].iter().cloned()); } }
            _ => {}
        }
    }
    v
}

fn short(r: &R) -> String { match r { Ok(v) => format!("Ok({})", v.len()), Err(e) => format!("Err({})", &e[..e.len().min(100)]) } }
fn nodig(s: &str) -> String { s.chars().map(|c| if c.is_ascii_digit() { '#' } else { c }).collect() }

fn kind(rf: &R, t: &R) -> Option<String> {
    match (rf, t) {
        (_, Err(e)) if e.starts_with("PANIC") => Some(format!("panic|{}", nodig(e))),
        (Ok(a), Ok(b)) if a == b => None,
        (Ok(_), Ok(_)) => Some("mismatch".into()),
        (Err(r), Err(_)) if r == "CAP" => None,
        (Err(_), Err(_)) => None,
        (_, Err(e)) if e == "CAP" => None,
        (Ok(_), Err(e)) => Some(format!("rejects_valid|{}", nodig(e))),
        (Err(r), Ok(_)) if r == "CAP" => None,
        (Err(r), Ok(_)) => Some(format!("accepts_invalid|{r}")),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    std::panic::set_hook(Box::new(|_| {}));
    let mode = a[1].as_str();
    if mode == "min" { return minimize(&a[2], &a[3], a.get(4).map(|s| s.as_str()).unwrap_or("main")); }
    let iters: u64 = a[2].parse().unwrap();
    let seed: u64 = a[3].parse().unwrap();
    let outdir = format!("{}/../lz4/finds_run", env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(&outdir).unwrap();
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    let mut seeds: Vec<Vec<u8>> = Vec::new();
    if mode == "fuzz" {
        for p in &a[4..] { let b = std::fs::read(p).unwrap(); if b.len() <= 200_000 { seeds.push(b); } }
    }
    let mut counts: HashMap<String, (u64, u64)> = HashMap::new();
    let mut done: u64 = 0;
    let t0 = std::time::Instant::now();
    let tlimit: u64 = std::env::var("TLIMIT").ok().and_then(|x| x.parse().ok()).unwrap_or(u64::MAX);
    for it in 0..iters {
        let inp = if mode == "fuzz" { let s = &seeds[rng.below(seeds.len())]; mutate(&mut rng, s, &seeds) } else { gen_valid(&mut rng) };
        // skip inputs whose first frame is legacy or skippable: by-design differences
        if t0.elapsed().as_secs() > tlimit { break; }
        done += 1;
        if inp.is_empty() { continue; }
        if inp.len() >= 4 {
            let m = u32::from_le_bytes(inp[..4].try_into().unwrap());
            if m == 0x184C2102 || (m & 0xFFFFFFF0) == 0x184D2A50 { continue; }
        }
        let rf = guard(|| strict_ref(&inp));
        let tp = guard(|| flex_patched(&inp));
        let tm = guard(|| flex_main(&inp));
        let tu = guard(|| flex_rel(&inp));
        if mode == "gen" { if let Ok(r) = &rf { let _ = r; } }
        for (tname, t) in [("patched", &tp), ("main", &tm), ("unsafe0142", &tu)] {
            if let Some(k) = kind(&rf, t) {
                let key = format!("{tname}|{k}");
                let e = counts.entry(key.clone()).or_insert((0, it));
                e.0 += 1;
                if e.0 <= 3 && tname != "main" {
                    let path = format!("{outdir}/{mode}-s{seed}-i{it}-{tname}.bin");
                    std::fs::write(&path, &inp).unwrap();
                    println!("{key:70} ref {} tgt {} -> {path}", short(&rf), short(t));
                }
            }
        }
        if it % 200000 == 0 && it > 0 { eprintln!("{it} iters {:.0}s", t0.elapsed().as_secs_f64()); }
    }
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort();
    println!("== summary mode={mode} seed={seed} iters_done={done} secs={:.0}", t0.elapsed().as_secs_f64());
    for (k, (c, first)) in v { println!("{c:8} {k} (first it {first})"); }
}

/// Generate a valid frame with the C encoder: random block size/mode/checksums, auto_flush with
/// random write sizes -> many uneven linked blocks.
fn gen_valid(rng: &mut Rng) -> Vec<u8> {
    let total = [0usize, 1, 100, 5000, 70000, 300000, 1_200_000][rng.below(7)] + rng.below(1000);
    let mut data = Vec::with_capacity(total);
    while data.len() < total {
        match rng.below(4) {
            0 => { let k = 1 + rng.below(2000); for _ in 0..k { data.push(rng.next() as u8); } }
            1 => { let k = 1 + rng.below(5000); let b = rng.next() as u8; data.extend(std::iter::repeat(b).take(k)); }
            _ => { if data.len() > 4 { let dist = 1 + rng.below(data.len().min(70000)); let k = 4 + rng.below(3000);
                     for _ in 0..k { let x = data[data.len() - dist]; data.push(x); } } else { data.push(1); } }
        }
    }
    data.truncate(total);
    let bs = match rng.below(4) { 0 => BlockSize::Max64KB, 1 => BlockSize::Max256KB, 2 => BlockSize::Max1MB, _ => BlockSize::Max4MB };
    let bm = if rng.below(3) == 0 { BlockMode::Independent } else { BlockMode::Linked };
    let mut b = lz4::EncoderBuilder::new();
    b.block_size(bs).block_mode(bm).level(rng.below(13) as u32)
        .checksum(if rng.below(2) == 0 { ContentChecksum::ChecksumEnabled } else { ContentChecksum::NoChecksum })
        .block_checksum(if rng.below(2) == 0 { BlockChecksum::BlockChecksumEnabled } else { BlockChecksum::NoBlockChecksum })
        .auto_flush(rng.below(4) != 0);
    if rng.below(2) == 0 { b.content_size(data.len() as u64); }
    let mut enc = b.build(Vec::new()).unwrap();
    let mut p = 0;
    while p < data.len() {
        let cap = [16, 300, 5000, 70000, 300000][rng.below(5)]; let k = (1 + rng.below(cap)).min(data.len() - p);
        enc.write_all(&data[p..p + k]).unwrap();
        p += k;
    }
    let (out, r) = enc.finish();
    r.unwrap();
    out
}

fn sig(d: &[u8], tgt: &str) -> Option<String> {
    let rf = guard(|| strict_ref(d));
    let t = guard(|| if tgt == "main" { flex_main(d) } else if tgt == "rel" { flex_rel(d) } else { flex_patched(d) });
    let k = kind(&rf, &t)?;
    let rs = match &rf { Ok(_) => "Ok".to_string(), Err(e) => e.clone() };
    let ts = match &t { Ok(_) => "Ok".to_string(), Err(e) => nodig(e) };
    Some(format!("{k} ref={rs} tgt={ts}"))
}

fn minimize(inp: &str, out: &str, tgt: &str) {
    let mut d = std::fs::read(inp).unwrap();
    let want = sig(&d, tgt).expect("input does not disagree");
    eprintln!("target sig: {want}");
    loop {
        let before = d.len();
        let mut n = (d.len() / 2).max(1);
        while n >= 1 {
            let mut i = 0;
            while i + n <= d.len() {
                let mut c = d.clone();
                c.drain(i..i + n);
                if sig(&c, tgt).as_deref() == Some(&want) { d = c; } else { i += n; }
            }
            if n == 1 { break; }
            n /= 2;
        }
        for i in 0..d.len() {
            for v in [0u8, b'A'] {
                if d[i] == v { continue; }
                let mut c = d.clone();
                c[i] = v;
                if sig(&c, tgt).as_deref() == Some(&want) { d = c; break; }
            }
        }
        if d.len() == before { break; }
    }
    std::fs::write(out, &d).unwrap();
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    println!("{out} {} bytes {hex}\n  sig: {want}", d.len());
}
