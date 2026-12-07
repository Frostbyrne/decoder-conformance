package main

import (
	"bytes"
	"compress/bzip2"
	"errors"
	"io"

	"github.com/andybalholm/brotli"
	gsnappy "github.com/golang/snappy"
	ksnappy "github.com/klauspost/compress/snappy"
	"github.com/klauspost/compress/zstd"
	lz4 "github.com/pierrec/lz4/v4"
	"github.com/ulikunitz/xz"
	"github.com/ulikunitz/xz/lzma"
)

const capLimit = 1 << 26

func capped(r io.Reader) ([]byte, error) {
	var buf bytes.Buffer
	n, err := io.Copy(&buf, io.LimitReader(r, capLimit+1))
	if n > capLimit {
		return nil, errCap
	}
	if err != nil {
		return nil, err
	}
	return buf.Bytes(), nil
}

var formatTargets = map[string][]string{
	"zstd":        {"klauspost_zstd_stream", "klauspost_zstd_all"},
	"lz4":         {"pierrec_lz4"},
	"xz":          {"ulikunitz_xz"},
	"lzma":        {"ulikunitz_lzma"},
	"brotli":      {"andybalholm_brotli"},
	"bzip2":       {"stdlib_bzip2"},
	"snappy":      {"golang_snappy", "klauspost_snappy"},
	"snappyframe": {"klauspost_snappy_frame"}, // reference = golang/snappy framed reader
}

func target(name string, in []byte) ([]byte, error) {
	switch name {
	case "klauspost_zstd_stream":
		d, err := zstd.NewReader(bytes.NewReader(in), zstd.WithDecoderMaxWindow(1<<31),
			zstd.WithDecoderConcurrency(1), zstd.WithDecoderMaxMemory(1<<40))
		if err != nil {
			return nil, err
		}
		defer d.Close()
		return capped(d)
	case "klauspost_zstd_all":
		d, err := zstd.NewReader(nil, zstd.WithDecoderMaxWindow(1<<31),
			zstd.WithDecoderConcurrency(1), zstd.WithDecoderMaxMemory(capLimit))
		if err != nil {
			return nil, err
		}
		defer d.Close()
		out, err := d.DecodeAll(in, nil)
		if errors.Is(err, zstd.ErrDecoderSizeExceeded) {
			return nil, errCap
		}
		if err == nil && len(out) > capLimit {
			return nil, errCap
		}
		return out, err
	case "pierrec_lz4":
		return capped(lz4.NewReader(bytes.NewReader(in)))
	case "ulikunitz_xz":
		r, err := xz.NewReader(bytes.NewReader(in))
		if err != nil {
			return nil, err
		}
		return capped(r)
	case "ulikunitz_lzma":
		r, err := lzma.NewReader(bytes.NewReader(in))
		if err != nil {
			return nil, err
		}
		return capped(r)
	case "andybalholm_brotli":
		return capped(brotli.NewReader(bytes.NewReader(in)))
	case "stdlib_bzip2":
		return capped(bzip2.NewReader(bytes.NewReader(in)))
	case "golang_snappy":
		if n, err := gsnappy.DecodedLen(in); err == nil && n > capLimit {
			return nil, errCap
		}
		return gsnappy.Decode(nil, in)
	case "klauspost_snappy":
		if n, err := ksnappy.DecodedLen(in); err == nil && n > capLimit {
			return nil, errCap
		}
		return ksnappy.Decode(nil, in)
	case "klauspost_snappy_frame":
		return capped(ksnappy.NewReader(bytes.NewReader(in)))
	case "golang_snappy_frame":
		return capped(gsnappy.NewReader(bytes.NewReader(in)))
	}
	panic("unknown target " + name)
}

func refFor(fmt string, in []byte) ([]byte, error) {
	if fmt == "snappyframe" {
		return target("golang_snappy_frame", in)
	}
	return reference(fmt, in)
}
