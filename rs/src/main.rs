use std::io::{Read, Write};

fn run(imp: &str, data: &[u8], dict: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match imp {
        "ruzstd" => {
            let mut dec = ruzstd::decoding::StreamingDecoder::new(data).map_err(|e| format!("{e:?}"))?;
            let _ = dict; // single-frame streaming decoder
            dec.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        "ruzstd_multi" => {
            // decode all frames, skipping skippable ones, like `zstd -d`
            let mut fd = ruzstd::decoding::FrameDecoder::new();
            if let Some(d) = dict {
                fd.add_dict(ruzstd::decoding::Dictionary::decode_dict(&d).map_err(|e| format!("{e:?}"))?).map_err(|e| format!("{e:?}"))?;
            }
            let mut src = data;
            while !src.is_empty() {
                match fd.reset(&mut src) {
                    Ok(()) => {}
                    Err(ruzstd::decoding::errors::FrameDecoderError::ReadFrameHeaderError(
                        ruzstd::decoding::errors::ReadFrameHeaderError::SkipFrame { length, .. },
                    )) => {
                        src = &src[length as usize..];
                        continue;
                    }
                    Err(e) => return Err(format!("{e:?}")),
                }
                fd.decode_blocks(&mut src, ruzstd::decoding::BlockDecodingStrategy::All).map_err(|e| format!("{e:?}"))?;
                out.extend(fd.collect().unwrap_or_default());
            }
        }
        "lz4_flex" => {
            let mut dec = lz4_flex::frame::FrameDecoder::new(data);
            dec.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        "lzma_rs_xz" => {
            lzma_rs::xz_decompress(&mut std::io::BufReader::new(data), &mut out).map_err(|e| format!("{e:?}"))?;
        }
        "lzma_rs_lzma" => {
            lzma_rs::lzma_decompress(&mut std::io::BufReader::new(data), &mut out).map_err(|e| format!("{e:?}"))?;
        }
        "lzma_rust2_xz" => {
            let mut r = lzma_rust2::XzReader::new(data, true);
            r.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        "lzma_rust2_lzma" => {
            let mut r = lzma_rust2::LzmaReader::new_mem_limit(data, u32::MAX, None).map_err(|e| format!("{e:?}"))?;
            r.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        "brotli" => {
            let mut r = brotli_decompressor::Decompressor::new(data, 4096);
            r.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        "structured_zstd" => {
            let mut dec = structured_zstd::decoding::StreamingDecoder::new(data);
            dec.read_to_end(&mut out).map_err(|e| format!("{e:?}"))?;
        }
        _ => return Err(format!("unknown impl {imp}")),
    }
    Ok(out)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[2]).unwrap();
    let dict = a.get(3).map(|p| std::fs::read(p).unwrap());
    match run(&a[1], &data, dict) {
        Ok(o) => { std::io::stdout().write_all(&o).unwrap(); }
        Err(e) => { eprintln!("ERR {e}"); std::process::exit(1); }
    }
}
