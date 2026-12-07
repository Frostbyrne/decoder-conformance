use std::io::Read;
const LIMIT: u64 = 1 << 26;
type R = Result<Vec<u8>, String>;
fn capped<Rd: Read>(r: Rd) -> R {
    let mut out = Vec::new();
    let mut t = r.take(LIMIT + 1);
    t.read_to_end(&mut out).map_err(|e| format!("{e}"))?;
    if out.len() as u64 > LIMIT { return Err("CAP".into()); }
    Ok(out)
}
fn reference(d: &[u8]) -> R { capped(lz4::Decoder::new(d).map_err(|e| e.to_string())?) }
fn flex(d: &[u8]) -> R { capped(lz4_flex::frame::FrameDecoder::new(d)) }
fn flex_main(d: &[u8]) -> R { capped(lz4_flex_main::frame::FrameDecoder::new(d)) }
fn flex_p(d: &[u8]) -> R { capped(lz4_flex_patched::frame::FrameDecoder::new(d)) }
fn short(r: &R) -> String {
    match r { Ok(v) => format!("Ok({} bytes) {:02x?}", v.len(), &v[..v.len().min(16)]), Err(e) => format!("Err({})", &e[..e.len().min(160)]) }
}
#[path = "bin/strict.rs"] mod strictmod;
use strictmod::strict;
fn main() {
    std::panic::set_hook(Box::new(|i| eprintln!("PANIC {i}")));
    for p in std::env::args().skip(1) {
        let d = std::fs::read(&p).unwrap();
        let r = std::panic::catch_unwind(|| reference(&d)).unwrap_or(Err("PANIC".into()));
        let f = std::panic::catch_unwind(|| flex(&d)).unwrap_or(Err("PANIC".into()));
        let m = std::panic::catch_unwind(|| flex_main(&d)).unwrap_or(Err("PANIC".into()));
        let q = std::panic::catch_unwind(|| flex_p(&d)).unwrap_or(Err("PANIC".into()));
        let s = std::panic::catch_unwind(|| strict(&d)).unwrap_or(Err("PANIC".into()));
        let mut dec = lz4_flex_main::frame::FrameDecoder::new(&d[..]);
        let mut seq = Vec::new();
        for _ in 0..6 { let mut o = Vec::new(); match dec.read_to_end(&mut o) { Ok(0) => { seq.push("Ok(0)".to_string()); break; } Ok(n) => seq.push(format!("Ok({n})")), Err(e) => { seq.push(format!("Err({e})")); break; } } }
        println!("  [main repeated read_to_end: {}]", seq.join(" , "));
        println!("{p} ({} B)\n  ref : {}\n  strict-ref: {}\n  0142(unsafe-decode): {}\n  main: {}\n  main+PRs: {}", d.len(), short(&r), short(&s), short(&f), short(&m), short(&q));
    }
}
