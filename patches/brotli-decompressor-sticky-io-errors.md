**Keep reporting InvalidData after the first error in `Decompressor` and `DecompressorWriter`**

The `std::io` wrappers report a decoding error only once. `DecompressorCustomIo` / `DecompressorWriterCustomIo` keep the error in `error_if_invalid_data: Option<ErrType>` and hand it out with `take()`. After that:
- `Decompressor::read` returns `Ok(0)`, which is a normal end of stream, for truncated and for corrupt input;
- `DecompressorWriter::write` returns `Ok(0)`, and `close()` and `into_inner()` report success.

`read_to_end` and `io::copy` stop at the first `Err`, so they are not affected. But any caller that calls again after an error sees a short stream that looks complete. Examples are a retry loop, an adapter that logs an error and keeps reading, an async compat layer that polls again, or the pattern behind #13. The `unwrap_or(Ok(0))` fallback dates from commit 092aa00 (January 2023, "Fix writer close/drop both taking from the error", for #21). It replaced a panic on the second `take().unwrap()`, and that panic was also the subject of #13.

Minimal repros:

```
truncated: 8f 02 80 68 65 6c   ("hello\n" cut off after "hel")
corrupt:   0e                  (empty last meta-block, non-zero padding bits)
```

| call sequence | `brotli -dc` 1.2.0 / libbrotli | master (e41b417, 6.4.2) | with this patch |
|---|---|---|---|
| truncated: `read` repeatedly (buffer 5) | error (`NeedsMoreInput` at EOF) | `Ok(3)`, `Err(InvalidData)`, `Ok(0)`, `Ok(0)`, … | `Ok(3)`, `Err(InvalidData)`, `Err(InvalidData)`, … |
| corrupt: `read` repeatedly | error (`PADDING_2`) | `Err(InvalidData)`, `Ok(0)`, … | `Err(InvalidData)`, `Err(InvalidData)`, … |
| corrupt: `write_all`, `write`, `close`, `into_inner` | n/a | `Err`, `Ok(0)`, `Ok(())`, `Ok(w)` | `Err`, `Err`, `Err`, `Err(w)` |
| truncated: `write_all`, `close`, `close`, `into_inner` | n/a | `Ok`, `Err`, `Ok(())`, `Ok(w)` | `Ok`, `Err`, `Err`, `Err(w)` |

Reference behaviour: libbrotli's `BrotliDecoderDecompressStream` keeps returning `BROTLI_DECODER_RESULT_ERROR` once a decoder instance has failed, and this crate's `BrotliDecompressStream` does the same (`is_fatal(s.error_code)` → `ResultFailure`). Only the I/O wrappers forget the failure. There is no format-spec clause for this, since it is about API semantics. The relevant contract is `std::io::Read`: `Ok(0)` means end of file. RFC 7932 §9.2/§9.3 make both repros invalid streams.

**The change is deliberately conservative**, because the API is generic:
- It touches only the `std` wrappers `DecompressorCustomAlloc` (and therefore `Decompressor`) and `DecompressorWriterCustomAlloc` (and therefore `DecompressorWriter`), where the error type is `io::Error`. Once the stored error has been handed out (`error_if_invalid_data.is_none()`, which happens only when an `InvalidData` error is returned), `read`, `write` and `close` return a new `io::Error::new(ErrorKind::InvalidData, "Invalid Data")`, the same error the constructors store. `into_inner` returns `Err(w)` after a failure.
- `DecompressorCustomIo` / `DecompressorWriterCustomIo` (the `no_std` / custom-`ErrType` layer) are unchanged. Making them sticky would need a way to produce a second `ErrType`, for example `ErrType: Clone` or a constructor callback. That is an API change, which I left for you to decide.
- Errors from the underlying reader or writer are passed through as before and do not poison the decoder. `WouldBlock` / `Interrupted` from a non-blocking source stay retryable.
- Successful streams are unaffected. After a clean end, `read` still returns `Ok(0)` and `write` still returns `Ok(0)` (`test_repeated_read_returns_zero`, `write_extra`). Reading after trailing garbage still returns `Err` once the junk is seen (`test_no_vanishing_bytes`), and now keeps returning it.
- `flush` is unchanged, because it does not decode anything.

Tests:
- New `test_read_after_error_keeps_failing` (`src/reader.rs`) reads both repros until the first error, then checks that three more `read` calls return `InvalidData`. It fails on master (`Ok(0)`) and passes with the patch.
- New `error_after_failure` (`src/writer.rs`) covers `write_all`, `write`, `close` and `into_inner` after a failing `write` (corrupt) and after a failing `close` (truncated). It fails on master and passes with the patch.
- `cargo test` passes: 134 unit, 105 + 6 + 6 + 2 integration and doc tests. `cargo test --features unsafe --lib` also passes (134), which covers the `HeapAlloc` variant of `Decompressor`.
- Corpus check: I decoded 464 files with `Decompressor::read_to_end` and with `DecompressorWriter::write_all` + `close` + `into_inner`, and compared the output with `brotli -dc` 1.2.0 and with brotli-decompressor 6.4.2. The files are 29 inputs at qualities 0/1/5/9/11 and windows 10/16/24, plus 29 large-window (`WBITS=30`) streams. 870 results match `brotli -dc`. The 58 failures are the 29 large-window files, which `brotli -dc` rejects too. No result differs from 6.4.2.

I found this while triaging differential-fuzzing results for brotli-decompressor against libbrotli. The patch and this description were written with an AI assistant (Claude). I checked the repros and the results above against the C reference (libbrotli / `brotli` CLI).

🤖 Generated with [Claude Code](https://claude.com/claude-code)
