use std::io::Read;
use std::panic::{catch_unwind, AssertUnwindSafe};
const LIMIT: u64 = 1 << 26;
type R = Result<Vec<u8>, String>;
fn capped<Rd: Read>(r: Rd) -> R {
    let mut out = Vec::new();
    let mut t = r.take(LIMIT + 1);
    t.read_to_end(&mut out).map_err(|e| format!("{e}"))?;
    if out.len() as u64 > LIMIT { return Err("CAP".into()); }
    Ok(out)
}
fn run(name: &str, d: &[u8]) -> R {
    let e = |x: &dyn std::fmt::Debug| format!("{x:?}");
    match name {
        "ref_xz" => capped(liblzma::read::XzDecoder::new_multi_decoder(d)),
        "ref_xz_single" => capped(liblzma::read::XzDecoder::new(d)),
        "ref_lzma" => { let s = liblzma::stream::Stream::new_lzma_decoder(u64::MAX).map_err(|e| e.to_string())?; capped(liblzma::read::XzDecoder::new_stream(d, s)) }
        "rs_rel_xz" => { let mut o = Vec::new(); lzma_rs_rel::xz_decompress(&mut std::io::BufReader::new(d), &mut o).map_err(|x| e(&x))?; Ok(o) }
        "rs_main_xz" => { let mut o = Vec::new(); lzma_rs_main::xz_decompress(&mut std::io::BufReader::new(d), &mut o).map_err(|x| e(&x))?; Ok(o) }
        "rs_rel_lzma" => { let mut o = Vec::new(); let opts = lzma_rs_rel::decompress::Options { memlimit: Some(1 << 28), ..Default::default() }; lzma_rs_rel::lzma_decompress_with_options(&mut std::io::BufReader::new(d), &mut o, &opts).map_err(|x| e(&x))?; Ok(o) }
        "rs_main_lzma" => { let mut o = Vec::new(); let opts = lzma_rs_main::decompress::Options { memlimit: Some(1 << 28), ..Default::default() }; lzma_rs_main::lzma_decompress_with_options(&mut std::io::BufReader::new(d), &mut o, &opts).map_err(|x| e(&x))?; Ok(o) }
        "r2_rel_xz" => capped(lzma_rust2_rel::XzReader::new(d, true)),
        "r2_main_xz" => capped(lzma_rust2_main::XzReader::new(d, true)),
        "r2_rel_lzma" => capped(lzma_rust2_rel::LzmaReader::new_mem_limit(d, 1 << 18, None).map_err(|x| e(&x))?),
        "r2_main_lzma" => capped(lzma_rust2_main::LzmaReader::new_mem_limit(d, 1 << 18, None).map_err(|x| e(&x))?),
        "r2_main_lzma_nolimit" => capped(lzma_rust2_main::LzmaReader::new_mem_limit(d, u32::MAX, None).map_err(|x| e(&x))?),
        "r2_main_xzstream" => stream_xz(lzma_rust2_main::XzStream::new(true), d),
        "r2_main_lzmastream" => { let st = lzma_rust2_main::LzmaStream::new_mem_limit(1 << 18, None); stream_lzma(st, d) }
        "xz_mt" => capped(lzma_rust2_main::XzReaderMt::new(std::io::Cursor::new(d.to_vec()), true, 2).map_err(|x| e(&x))?),
        "r2_main_lzma_strict" => { let mut r = lzma_rust2_main::LzmaReader::new_mem_limit(d, 1 << 18, None).map_err(|x| e(&x))?; r.set_relaxed_end_condition(false); capped(r) }
        "r2_index_usize" => { let n = lzma_rust2_main::xz_uncompressed_size(std::io::Cursor::new(d)).map_err(|x| e(&x))?; Err(format!("xz_uncompressed_size() = {n}")) }
        _ => panic!("unknown {name}"),
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let names: Vec<&str> = a[1].split(',').collect();
    let quiet_panic = std::env::var("SHOWPANIC").is_err();
    if quiet_panic { std::panic::set_hook(Box::new(|_| {})); }
    for p in &a[2..] {
        let d = std::fs::read(p).unwrap();
        println!("== {p} ({} bytes)", d.len());
        let mut refout: Option<R> = None;
        for n in &names {
            let r = match catch_unwind(AssertUnwindSafe(|| run(n, &d))) {
                Ok(r) => r,
                Err(pn) => Err(format!("PANIC: {}", pn.downcast_ref::<String>().cloned().or_else(|| pn.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default())),
            };
            let tag = match (&refout, &r) { (Some(Ok(x)), Ok(y)) => if x == y { " [==ref]" } else { " [MISMATCH]" }, _ => "" };
            match &r { Ok(v) => println!("  {n:14} Ok({} bytes){tag}", v.len()), Err(s) => println!("  {n:14} Err({s})") }
            if refout.is_none() { refout = Some(r); }
        }
    }
}

fn stream_xz(mut st: lzma_rust2_main::XzStream, d: &[u8]) -> R {
    let mut out = Vec::new(); let mut buf = vec![0u8; 1 << 16]; let mut pos = 0;
    loop {
        let r = st.process(&d[pos..], &mut buf, lzma_rust2_main::Action::Finish).map_err(|x| format!("{x:?}"))?;
        pos += r.bytes_consumed; out.extend_from_slice(&buf[..r.bytes_produced]);
        if out.len() as u64 > LIMIT { return Err("CAP".into()); }
        if r.status == lzma_rust2_main::Status::StreamEnd { if pos < d.len() { return Err(format!("StreamEnd with {} trailing", d.len()-pos)); } return Ok(out); }
        if r.bytes_consumed == 0 && r.bytes_produced == 0 { return Err("no progress (truncated?)".into()); }
    }
}
fn stream_lzma(mut st: lzma_rust2_main::LzmaStream, d: &[u8]) -> R {
    let mut out = Vec::new(); let mut buf = vec![0u8; 1 << 16]; let mut pos = 0;
    loop {
        let r = st.process(&d[pos..], &mut buf, lzma_rust2_main::Action::Finish).map_err(|x| format!("{x:?}"))?;
        pos += r.bytes_consumed; out.extend_from_slice(&buf[..r.bytes_produced]);
        if out.len() as u64 > LIMIT { return Err("CAP".into()); }
        if r.status == lzma_rust2_main::Status::StreamEnd { return Ok(out); }
        if r.bytes_consumed == 0 && r.bytes_produced == 0 { return Err("no progress (truncated?)".into()); }
    }
}
