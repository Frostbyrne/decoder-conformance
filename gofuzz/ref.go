package main

/*
#cgo pkg-config: libzstd liblz4 liblzma libbrotlidec
#cgo LDFLAGS: -lsnappy -lbz2
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <zstd.h>
#include <lz4frame.h>
#include <lzma.h>
#include <brotli/decode.h>
#include <bzlib.h>
#include <snappy-c.h>

#define CAP ((size_t)1 << 26)

// All reference decoders write into out (capacity CAP+1). Return codes:
//  0 ok, *outlen = bytes; 1 error (msg in err); 2 output exceeded CAP.
static void setmsg(char *err, const char *m) { strncpy(err, m, 255); err[255] = 0; }

static int ref_zstd(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err) {
	ZSTD_DStream *d = ZSTD_createDStream();
	ZSTD_DCtx_setParameter(d, ZSTD_d_windowLogMax, 31);
	ZSTD_inBuffer ib = { in, inlen, 0 };
	ZSTD_outBuffer ob = { out, CAP + 1, 0 };
	size_t r = 1;
	int rc = 0;
	while (1) {
		r = ZSTD_decompressStream(d, &ob, &ib);
		if (ZSTD_isError(r)) { setmsg(err, ZSTD_getErrorName(r)); rc = 1; break; }
		if (ob.pos > CAP) { rc = 2; break; }
		if (ib.pos == ib.size && ob.pos < ob.size) {
			if (r != 0) { setmsg(err, "truncated"); rc = 1; }
			break;
		}
	}
	*outlen = ob.pos;
	ZSTD_freeDStream(d);
	return rc;
}

// Like the lz4 CLI: concatenated frames (and skippable frames) are decoded in sequence.
static int ref_lz4(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err) {
	LZ4F_dctx *d; LZ4F_createDecompressionContext(&d, LZ4F_VERSION);
	size_t ip = 0, op = 0, r = 1; int rc = 0;
	if (inlen == 0) { setmsg(err, "empty input"); LZ4F_freeDecompressionContext(d); *outlen = 0; return 1; }
	while (1) {
		size_t isz = inlen - ip, osz = CAP + 1 - op;
		r = LZ4F_decompress(d, out + op, &osz, in + ip, &isz, NULL);
		if (LZ4F_isError(r)) { setmsg(err, LZ4F_getErrorName(r)); rc = 1; break; }
		ip += isz; op += osz;
		if (op > CAP) { rc = 2; break; }
		if (ip == inlen && osz == 0) {
			if (r != 0) { setmsg(err, "truncated"); rc = 1; }
			break;
		}
		if (r == 0 && ip == inlen) break;
	}
	*outlen = op;
	LZ4F_freeDecompressionContext(d);
	return rc;
}

static int ref_lzma_common(lzma_stream *s, const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err, int alone) {
	s->next_in = in; s->avail_in = inlen;
	s->next_out = out; s->avail_out = CAP + 1;
	int rc = 0;
	while (1) {
		lzma_ret r = lzma_code(s, LZMA_FINISH);
		if (r == LZMA_STREAM_END) {
			// .lzma: liblzma's alone decoder stops at end marker / known size; trailing bytes
			// are left unconsumed (xz CLI then errors unless --single-stream). Treat as ok.
			break;
		}
		if (r != LZMA_OK) {
			char b[64]; snprintf(b, sizeof b, "lzma_ret=%d", (int)r); setmsg(err, b); rc = 1; break;
		}
		if (s->avail_out == 0) { rc = 2; break; }
	}
	*outlen = CAP + 1 - s->avail_out;
	if (rc == 0 && *outlen > CAP) rc = 2;
	lzma_end(s);
	return rc;
}

static int ref_xz(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err) {
	lzma_stream s = LZMA_STREAM_INIT;
	if (lzma_stream_decoder(&s, UINT64_MAX, LZMA_CONCATENATED) != LZMA_OK) { setmsg(err, "init"); return 1; }
	return ref_lzma_common(&s, in, inlen, out, outlen, err, 0);
}

static int ref_lzma(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err, size_t *consumed) {
	lzma_stream s = LZMA_STREAM_INIT;
	if (lzma_alone_decoder(&s, UINT64_MAX) != LZMA_OK) { setmsg(err, "init"); return 1; }
	s.next_in = in; s.avail_in = inlen;
	int rc = ref_lzma_common(&s, in, inlen, out, outlen, err, 1);
	*consumed = inlen - s.avail_in;
	return rc;
}

// Strict like the brotli CLI: bytes after the end of the stream are an error.
static int ref_brotli(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err) {
	BrotliDecoderState *d = BrotliDecoderCreateInstance(NULL, NULL, NULL);
	BrotliDecoderSetParameter(d, BROTLI_DECODER_PARAM_LARGE_WINDOW, 0);
	size_t ain = inlen, aout = CAP + 1; const uint8_t *nin = in; uint8_t *nout = out;
	int rc = 0;
	while (1) {
		BrotliDecoderResult r = BrotliDecoderDecompressStream(d, &ain, &nin, &aout, &nout, NULL);
		if (r == BROTLI_DECODER_RESULT_SUCCESS) { if (ain) { setmsg(err, "TRAILING"); rc = 1; } break; }
		if (r == BROTLI_DECODER_RESULT_ERROR) { setmsg(err, BrotliDecoderErrorString(BrotliDecoderGetErrorCode(d))); rc = 1; break; }
		if (r == BROTLI_DECODER_RESULT_NEEDS_MORE_INPUT) { setmsg(err, "truncated"); rc = 1; break; }
		if (aout == 0) { rc = 2; break; }
	}
	*outlen = CAP + 1 - aout;
	BrotliDecoderDestroyInstance(d);
	return rc;
}

// Like the bzip2 CLI: concatenated streams decoded; trailing non-"BZh" garbage after a complete
// stream is ignored (CLI warns). Empty input is an error for the library (CLI: also error).
static int ref_bzip2(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err, int *trailing) {
	size_t ip = 0, op = 0; int rc = 0, nstreams = 0; *trailing = 0;
	while (1) {
		if (nstreams > 0 && (inlen - ip < 3 || memcmp(in + ip, "BZh", 3) != 0)) { if (ip < inlen) *trailing = 1; break; }
		bz_stream s; memset(&s, 0, sizeof s);
		if (BZ2_bzDecompressInit(&s, 0, 0) != BZ_OK) { setmsg(err, "init"); rc = 1; break; }
		s.next_in = (char *)in + ip; s.avail_in = inlen - ip;
		s.next_out = (char *)out + op; s.avail_out = CAP + 1 - op;
		int r;
		while (1) {
			r = BZ2_bzDecompress(&s);
			if (r != BZ_OK) break;
			if (s.avail_out == 0) break;
			if (s.avail_in == 0) { r = -100; break; }
		}
		ip = inlen - s.avail_in; op = CAP + 1 - s.avail_out;
		BZ2_bzDecompressEnd(&s);
		if (op > CAP) { rc = 2; break; }
		if (r == -100) { setmsg(err, "truncated"); rc = 1; break; }
		if (r != BZ_STREAM_END) { char b[64]; snprintf(b, sizeof b, "bz=%d", r); setmsg(err, b); rc = 1; break; }
		nstreams++;
		if (ip == inlen) break;
	}
	*outlen = op;
	return rc;
}

static int ref_snappy(const uint8_t *in, size_t inlen, uint8_t *out, size_t *outlen, char *err) {
	size_t n;
	if (snappy_uncompressed_length((const char *)in, inlen, &n) != SNAPPY_OK) { setmsg(err, "bad length"); return 1; }
	if (n > CAP) return 2;
	size_t o = CAP + 1;
	if (snappy_uncompress((const char *)in, inlen, (char *)out, &o) != SNAPPY_OK) { setmsg(err, "invalid"); return 1; }
	*outlen = o;
	return 0;
}
*/
import "C"

import (
	"errors"
	"unsafe"
)

var errCap = errors.New("CAP")

var refBuf = C.malloc(C.size_t(capLimit + 1))

// refLzmaConsumed: number of input bytes the alone decoder consumed (for trailing-data triage).
var refLzmaConsumed int
var refBzTrailing bool

func reference(fmt string, in []byte) ([]byte, error) {
	var ip *C.uint8_t
	if len(in) > 0 {
		ip = (*C.uint8_t)(unsafe.Pointer(&in[0]))
	} else {
		ip = (*C.uint8_t)(refBuf) // never read when len==0
	}
	n := C.size_t(len(in))
	out := (*C.uint8_t)(refBuf)
	var olen C.size_t
	var errb [256]C.char
	var rc C.int
	switch fmt {
	case "zstd":
		rc = C.ref_zstd(ip, n, out, &olen, &errb[0])
	case "lz4":
		rc = C.ref_lz4(ip, n, out, &olen, &errb[0])
	case "xz":
		rc = C.ref_xz(ip, n, out, &olen, &errb[0])
	case "lzma":
		var cons C.size_t
		rc = C.ref_lzma(ip, n, out, &olen, &errb[0], &cons)
		refLzmaConsumed = int(cons)
	case "brotli":
		rc = C.ref_brotli(ip, n, out, &olen, &errb[0])
	case "bzip2":
		var tr C.int
		rc = C.ref_bzip2(ip, n, out, &olen, &errb[0], &tr)
		refBzTrailing = tr != 0
	case "snappy":
		rc = C.ref_snappy(ip, n, out, &olen, &errb[0])
	default:
		return nil, errors.New("no reference")
	}
	switch rc {
	case 0:
		return C.GoBytes(unsafe.Pointer(refBuf), C.int(olen)), nil
	case 2:
		return nil, errCap
	}
	return nil, errors.New("ref: " + C.GoString(&errb[0]))
}
