//! In-process differential fuzzer: mutate reference-encoded streams, decode with the reference C
//! library and with pure-Rust decoders, and report disagreements, panics and slow inputs.
use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

const LIMIT: u64 = 1 << 26; // output cap (64 MiB) for both sides

type R = Result<Vec<u8>, String>;

fn capped<Rd: Read>(r: Rd) -> R {
    let mut out = Vec::new();
    let mut t = r.take(LIMIT + 1);
    t.read_to_end(&mut out).map_err(|e| format!("{e}"))?;
    if out.len() as u64 > LIMIT { return Err("CAP".into()); }
    Ok(out)
}

fn reference(fmt: &str, d: &[u8]) -> R {
    match fmt {
        "zstd" => {
            let mut dec = zstd::stream::read::Decoder::with_buffer(d).map_err(|e| e.to_string())?;
            dec.window_log_max(31).map_err(|e| e.to_string())?;
            capped(dec)
        }
        "lz4" => capped(lz4::Decoder::new(d).map_err(|e| e.to_string())?),
        "xz" => capped(liblzma::read::XzDecoder::new_multi_decoder(d)),
        "lzma" => {
            let s = liblzma::stream::Stream::new_lzma_decoder(u64::MAX).map_err(|e| e.to_string())?;
            capped(liblzma::read::XzDecoder::new_stream(d, s))
        }
        "brotli" => capped(brotlic::DecompressorReader::new(d)),
        _ => unreachable!(),
    }
}

fn target(name: &str, d: &[u8]) -> R {
    let e = |x: &dyn std::fmt::Debug| format!("{x:?}");
    match name {
        "ruzstd" => {
            // decode all frames, skipping skippable frames, like libzstd
            let mut fd = ruzstd::decoding::FrameDecoder::new();
            let mut src = d;
            let mut out = Vec::new();
            loop {
                if src.is_empty() { break; }
                match fd.reset(&mut src) {
                    Ok(()) => {}
                    Err(ruzstd::decoding::errors::FrameDecoderError::ReadFrameHeaderError(
                        ruzstd::decoding::errors::ReadFrameHeaderError::SkipFrame { length, .. })) => {
                        if (length as usize) > src.len() { return Err("skip past end".into()); }
                        src = &src[length as usize..];
                        continue;
                    }
                    Err(x) => return Err(e(&x)),
                }
                loop {
                    fd.decode_blocks(&mut src, ruzstd::decoding::BlockDecodingStrategy::UptoBytes(1 << 20)).map_err(|x| e(&x))?;
                    if let Some(c) = fd.collect() { out.extend(c); }
                    if out.len() as u64 > LIMIT { return Err("CAP".into()); }
                    if fd.is_finished() { break; }
                }
                if let Some(c) = fd.collect() { out.extend(c); }
            }
            Ok(out)
        }
        "structured_zstd" => capped(structured_zstd::decoding::StreamingDecoder::new(d)),
        "lz4_flex" => capped(lz4_flex::frame::FrameDecoder::new(d)),
        "lzma_rs_xz" => {
            let mut out = Vec::new();
            lzma_rs::xz_decompress(&mut std::io::BufReader::new(d), &mut out).map_err(|x| e(&x))?;
            Ok(out)
        }
        "lzma_rs_lzma" => {
            let mut out = Vec::new();
            let opts = lzma_rs::decompress::Options { memlimit: Some(1 << 28), ..Default::default() };
            lzma_rs::lzma_decompress_with_options(&mut std::io::BufReader::new(d), &mut out, &opts).map_err(|x| e(&x))?;
            Ok(out)
        }
        "lzma_rust2_xz" => capped(lzma_rust2::XzReader::new(d, true)),
        "lzma_rust2_lzma" => capped(lzma_rust2::LzmaReader::new_mem_limit(d, 1 << 18, None).map_err(|x| e(&x))?),
        "brotli_decompressor" => capped(brotli_decompressor::Decompressor::new(d, 4096)),
        _ => unreachable!(),
    }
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
            7 if len > 0 => { // header-focused flip
                let i = rng.below(len.min(24)); v[i] ^= 1 << rng.below(8); }
            8 if len > 4 => { // overwrite a little-endian u32 with an interesting value
                let i = rng.below(len - 3); let val: u32 = [0, 1, 0xffff_ffff, 0x8000_0000, 0x7fff_ffff, 0x10000, 0x400000][rng.below(7)];
                v[i..i + 4].copy_from_slice(&val.to_le_bytes()); }
            _ => {}
        }
    }
    v
}

fn short(r: &R) -> String {
    match r { Ok(v) => format!("Ok({} bytes)", v.len()), Err(e) => format!("Err({})", &e[..e.len().min(120)]) }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let fmt = a[1].clone();
    let targets: Vec<String> = a[2].split(',').map(String::from).collect();
    let iters: u64 = a[3].parse().unwrap();
    let seed: u64 = a[4].parse().unwrap();
    let outdir = format!("{}/finds/{}", env!("CARGO_MANIFEST_DIR"), fmt);
    std::fs::create_dir_all(&outdir).unwrap();
    let mut seeds: Vec<Vec<u8>> = Vec::new();
    for p in &a[5..] {
        let b = std::fs::read(p).unwrap();
        if b.len() <= 200_000 { seeds.push(b); }
    }
    std::panic::set_hook(Box::new(|_| {}));
    let mut rng = Rng(seed | 1);
    let mut seen = std::collections::HashSet::new();
    for it in 0..iters {
        let s = &seeds[rng.below(seeds.len())];
        let inp = mutate(&mut rng, s, &seeds);
        let rf = match catch_unwind(AssertUnwindSafe(|| reference(&fmt, &inp))) { Ok(r) => r, Err(_) => Err("REF PANIC".into()) };
        for t in &targets {
            let t0 = Instant::now();
            let res = catch_unwind(AssertUnwindSafe(|| target(t, &inp)));
            let dt = t0.elapsed().as_secs_f64();
            let (kind, detail) = match &res {
                Err(p) => {
                    let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    ("panic", msg)
                }
                Ok(tr) => match (&rf, tr) {
                    (Ok(x), Ok(y)) if x == y => if dt > 2.0 { ("slow", format!("{dt:.1}s")) } else { continue },
                    (Ok(_), Ok(_)) => ("mismatch", format!("ref {} vs tgt {}", short(&rf), short(tr))),
                    (Ok(_), Err(e)) if e != "CAP" => ("rejects_valid", format!("ref {} vs tgt {}", short(&rf), short(tr))),
                    (Err(re), Ok(_)) if re != "CAP" => ("accepts_invalid", format!("ref {} vs tgt {}", short(&rf), short(tr))),
                    _ => if dt > 2.0 { ("slow", format!("{dt:.1}s")) } else { continue },
                },
            };
            let key = format!("{t}:{kind}:{}", detail.chars().filter(|c| !c.is_ascii_digit()).take(60).collect::<String>());
            if seen.insert(key.clone()) {
                let path = format!("{outdir}/{t}-{kind}-{seed}-{it}.bin");
                std::fs::write(&path, &inp).unwrap();
                println!("{t:20} {kind:15} {detail:.200} -> {path}");
            }
        }
    }
    eprintln!("done {iters} iters fmt={fmt}");
}
