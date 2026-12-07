// shared strict oracle (also included by main.rs); as a bin it's a CLI.
#[allow(dead_code)]
pub fn strict(d: &[u8]) -> Result<Vec<u8>, String> {
    use lz4::liblz4::*;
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
                break Err(std::ffi::CStr::from_ptr(LZ4F_getErrorName(r)).to_string_lossy().into_owned());
            }
            pos += src;
            out.extend_from_slice(&buf[..dst]);
            if out.len() > 1 << 26 { break Err("CAP".into()); }
            if r == 0 { break Ok(out); }
            if pos == d.len() && dst == 0 && src == 0 { break Err("TRUNCATED".into()); }
        };
        LZ4F_freeDecompressionContext(ctx);
        res
    }
}
#[allow(dead_code)]
fn main() {}
