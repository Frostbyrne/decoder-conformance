package main

import (
	"bytes"
	"os"
	"path/filepath"

	gsnappy "github.com/golang/snappy"
)

func main() {
	in, out := os.Args[1], os.Args[2]
	fs, _ := filepath.Glob(filepath.Join(in, "*"))
	for _, f := range fs {
		b, _ := os.ReadFile(f)
		if len(b) > 600_000 {
			b = b[:150_000]
		}
		n := filepath.Base(f)
		os.WriteFile(filepath.Join(out, "snappy", n+".sz"), gsnappy.Encode(nil, b), 0o644)
		var w bytes.Buffer
		sw := gsnappy.NewBufferedWriter(&w)
		sw.Write(b)
		sw.Close()
		os.WriteFile(filepath.Join(out, "snappyframe", n+".sz"), w.Bytes(), 0o644)
	}
}
