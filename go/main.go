package main

import (
	"bytes"
	"fmt"
	"io"
	"os"

	"github.com/andybalholm/brotli"
	"github.com/klauspost/compress/zstd"
	lz4 "github.com/pierrec/lz4/v4"
	"github.com/ulikunitz/xz"
	"github.com/ulikunitz/xz/lzma"
)

func main() {
	imp, path := os.Args[1], os.Args[2]
	data, err := os.ReadFile(path)
	if err != nil {
		panic(err)
	}
	var r io.Reader
	src := bytes.NewReader(data)
	switch imp {
	case "klauspost_zstd":
		opts := []zstd.DOption{zstd.WithDecoderMaxWindow(1 << 31), zstd.WithDecoderConcurrency(1)}
		if len(os.Args) > 3 {
			d, _ := os.ReadFile(os.Args[3])
			opts = append(opts, zstd.WithDecoderDicts(d))
		}
		dec, e := zstd.NewReader(src, opts...)
		if e != nil {
			fail(e)
		}
		r = dec
	case "klauspost_zstd_all":
		opts := []zstd.DOption{zstd.WithDecoderMaxWindow(1 << 31), zstd.WithDecoderMaxMemory(1 << 34)}
		if len(os.Args) > 3 {
			d, _ := os.ReadFile(os.Args[3])
			opts = append(opts, zstd.WithDecoderDicts(d))
		}
		dec, e := zstd.NewReader(nil, opts...)
		if e != nil {
			fail(e)
		}
		out, e := dec.DecodeAll(data, nil)
		if e != nil {
			fail(e)
		}
		os.Stdout.Write(out)
		return
	case "pierrec_lz4":
		r = lz4.NewReader(src)
	case "ulikunitz_xz":
		x, e := xz.NewReader(src)
		if e != nil {
			fail(e)
		}
		r = x
	case "ulikunitz_lzma":
		x, e := lzma.NewReader(src)
		if e != nil {
			fail(e)
		}
		r = x
	case "andybalholm_brotli":
		r = brotli.NewReader(src)
	default:
		fail(fmt.Errorf("unknown impl"))
	}
	if _, e := io.Copy(os.Stdout, r); e != nil {
		fail(e)
	}
}

func fail(e error) {
	fmt.Fprintln(os.Stderr, "ERR", e)
	os.Exit(1)
}
