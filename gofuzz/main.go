// In-process differential fuzzer: mutate reference-encoded streams, decode with the reference C
// library (cgo) and with pure-Go decoders, report mismatch / rejects_valid / accepts_invalid /
// panic / slow / hang (deduped). Mirrors ../fuzz/src/main.rs.
//
//	gofuzz fuzz <fmt> <seconds> <seed> <seed files...>
//	gofuzz check <fmt> <file>      (print reference and target results for one input)
package main

import (
	"bytes"
	"fmt"
	"os"
	"path/filepath"
	"runtime/debug"
	"strings"
	"sync/atomic"
	"time"
	"unicode"
)

type rng uint64

func (r *rng) next() uint64 {
	x := uint64(*r)
	x ^= x << 13
	x ^= x >> 7
	x ^= x << 17
	*r = rng(x)
	return x
}
func (r *rng) below(n int) int {
	if n <= 0 {
		return 0
	}
	return int(r.next() % uint64(n))
}

func mutate(r *rng, seed []byte, others [][]byte) []byte {
	v := append([]byte(nil), seed...)
	n := 1 + r.below(4)
	for k := 0; k < n; k++ {
		l := len(v)
		switch r.below(10) {
		case 0:
			if l > 0 {
				v[r.below(l)] ^= 1 << r.below(8)
			}
		case 1:
			if l > 0 {
				v[r.below(l)] = byte(r.next())
			}
		case 2:
			if l > 0 {
				v[r.below(l)] = []byte{0, 0xff, 0x7f, 0x80, 1}[r.below(5)]
			}
		case 3:
			if l > 1 {
				i := r.below(l)
				if i < 1 {
					i = 1
				}
				v = v[:i]
			}
		case 4:
			i := r.below(l + 1)
			c := 1 + r.below(8)
			ins := make([]byte, c)
			for j := range ins {
				ins[j] = byte(r.next())
			}
			v = append(v[:i], append(ins, v[i:]...)...)
		case 5:
			if l > 2 {
				i := r.below(l)
				c := 1 + r.below(16)
				if c > l-i {
					c = l - i
				}
				v = append(v[:i], v[i+c:]...)
			}
		case 6:
			if len(others) > 0 {
				v = append(v, others[r.below(len(others))]...)
			}
		case 7:
			if l > 0 {
				m := l
				if m > 24 {
					m = 24
				}
				v[r.below(m)] ^= 1 << r.below(8)
			}
		case 8:
			if l > 4 {
				i := r.below(l - 3)
				vals := []uint32{0, 1, 0xffffffff, 0x80000000, 0x7fffffff, 0x10000, 0x400000}
				x := vals[r.below(len(vals))]
				v[i], v[i+1], v[i+2], v[i+3] = byte(x), byte(x>>8), byte(x>>16), byte(x>>24)
			}
		case 9: // tail-focused flip (checksums / footers live there)
			if l > 0 {
				m := l
				if m > 16 {
					m = 16
				}
				v[l-1-r.below(m)] ^= 1 << r.below(8)
			}
		}
	}
	return v
}

func short(b []byte, err error) string {
	if err != nil {
		s := err.Error()
		if len(s) > 120 {
			s = s[:120]
		}
		return "Err(" + s + ")"
	}
	return fmt.Sprintf("Ok(%d bytes)", len(b))
}

type result struct {
	out []byte
	err error
	pan string
	dt  time.Duration
}

func runTarget(name string, in []byte) (res result) {
	t0 := time.Now()
	defer func() {
		res.dt = time.Since(t0)
		if p := recover(); p != nil {
			res.pan = fmt.Sprint(p)
			if res.pan == "" {
				res.pan = "panic"
			}
		}
	}()
	res.out, res.err = target(name, in)
	return
}

var curStart atomic.Int64 // unix nanos of current target start, 0 = idle
var curName atomic.Value

func main() {
	debug.SetMemoryLimit(3 << 30)
	switch os.Args[1] {
	case "check":
		check(os.Args[2], os.Args[3])
	case "fuzz":
		fuzz()
	case "min":
		minimize(os.Args[2], os.Args[3], os.Args[4], os.Args[5])
	default:
		fmt.Println("usage")
	}
}

func check(fmtName, path string) {
	in, err := os.ReadFile(path)
	if err != nil {
		panic(err)
	}
	t0 := time.Now()
	ro, re := refFor(fmtName, in)
	fmt.Printf("%-24s %s  (%.2fs) sha=%x\n", "reference", short(ro, re), time.Since(t0).Seconds(), hash(ro))
	for _, t := range formatTargets[fmtName] {
		r := runTarget(t, in)
		if r.pan != "" {
			fmt.Printf("%-24s PANIC %s\n", t, r.pan)
			continue
		}
		fmt.Printf("%-24s %s  (%.2fs) sha=%x\n", t, short(r.out, r.err), r.dt.Seconds(), hash(r.out))
		if re == nil && r.err == nil && !bytes.Equal(ro, r.out) {
			n := len(ro)
			if len(r.out) < n {
				n = len(r.out)
			}
			i := 0
			for i < n && ro[i] == r.out[i] {
				i++
			}
			fmt.Printf("%-24s first difference at offset %d\n", "", i)
		}
	}
}

func hash(b []byte) uint64 {
	h := uint64(1469598103934665603)
	for _, c := range b {
		h = (h ^ uint64(c)) * 1099511628211
	}
	return h
}

func normKey(s string) string {
	var b strings.Builder
	for _, c := range s {
		if !unicode.IsDigit(c) {
			b.WriteRune(c)
		}
		if b.Len() >= 70 {
			break
		}
	}
	return b.String()
}

func fuzz() {
	fmtName := os.Args[2]
	var secs, seed int64
	fmt.Sscan(os.Args[3], &secs)
	fmt.Sscan(os.Args[4], &seed)
	exe, _ := os.Executable()
	base := filepath.Dir(exe)
	outdir := filepath.Join(base, "raw", fmtName)
	os.MkdirAll(outdir, 0o755)
	curPath := filepath.Join(base, "raw", fmt.Sprintf("cur-%s-%d.bin", fmtName, seed))
	targets := formatTargets[fmtName]

	var seeds [][]byte
	dropped := 0
	for _, p := range os.Args[5:] {
		b, err := os.ReadFile(p)
		if err != nil || len(b) > 200_000 {
			continue
		}
		// drop seeds a target already disagrees on (e.g. ulikunitz/xz lacks BCJ/delta filters):
		// those divergences are found by the valid-stream harness, not here.
		ro, re := refFor(fmtName, b)
		ok := re == nil
		for _, t := range targets {
			r := runTarget(t, b)
			if r.pan != "" || r.err != nil || !bytes.Equal(r.out, ro) {
				ok = false
			}
		}
		if !ok {
			dropped++
			continue
		}
		seeds = append(seeds, b)
	}
	fmt.Fprintf(os.Stderr, "fmt=%s seeds=%d dropped=%d\n", fmtName, len(seeds), dropped)
	if len(seeds) == 0 {
		return
	}

	go func() { // hang watchdog
		for {
			time.Sleep(time.Second)
			st := curStart.Load()
			if st != 0 && time.Since(time.Unix(0, st)) > 30*time.Second {
				name, _ := curName.Load().(string)
				data, _ := os.ReadFile(curPath)
				p := filepath.Join(outdir, fmt.Sprintf("%s-hang-%d-%d.bin", name, seed, time.Now().Unix()))
				os.WriteFile(p, data, 0o644)
				fmt.Printf("%-24s %-15s >30s -> %s\n", name, "hang", p)
				os.Exit(3)
			}
		}
	}()

	r := rng(uint64(seed) | 1)
	seen := map[string]bool{}
	deadline := time.Now().Add(time.Duration(secs) * time.Second)
	var it int64
	for ; time.Now().Before(deadline); it++ {
		inp := mutate(&r, seeds[r.below(len(seeds))], seeds)
		os.WriteFile(curPath, inp, 0o644) // for crash/hang recovery by the supervisor
		t0 := time.Now()
		ro, re := refFor(fmtName, inp)
		refDt := time.Since(t0)
		for _, t := range targets {
			curName.Store(t)
			curStart.Store(time.Now().UnixNano())
			res := runTarget(t, inp)
			curStart.Store(0)
			var kind, detail string
			slow := res.dt > 2*time.Second && res.dt > 10*refDt
			switch {
			case res.pan != "":
				kind, detail = "panic", res.pan
			case re == nil && res.err == nil:
				if !bytes.Equal(ro, res.out) {
					kind, detail = "mismatch", fmt.Sprintf("ref %s vs tgt %s", short(ro, re), short(res.out, res.err))
				}
			case re == nil && res.err != errCap:
				kind, detail = "rejects_valid", fmt.Sprintf("tgt %s", short(res.out, res.err))
			case re != nil && re != errCap && res.err == nil:
				kind, detail = "accepts_invalid", fmt.Sprintf("ref %s vs tgt %s", short(ro, re), short(res.out, res.err))
			}
			if kind == "" && slow {
				kind, detail = "slow", fmt.Sprintf("%.1fs (ref %.2fs)", res.dt.Seconds(), refDt.Seconds())
			}
			if kind == "" {
				continue
			}
			key := t + ":" + kind + ":" + normKey(detail)
			if kind == "panic" {
				key = t + ":panic:" + normKey(firstLine(res.pan))
			}
			if !seen[key] {
				seen[key] = true
				p := filepath.Join(outdir, fmt.Sprintf("%s-%s-%d-%d.bin", t, kind, seed, it))
				os.WriteFile(p, inp, 0o644)
				fmt.Printf("%-24s %-15s %.200s -> %s\n", t, kind, detail, p)
			}
		}
	}
	os.Remove(curPath)
	fmt.Fprintf(os.Stderr, "done %d iters fmt=%s seed=%d\n", it, fmtName, seed)
}

func firstLine(s string) string {
	if i := strings.IndexByte(s, '\n'); i >= 0 {
		return s[:i]
	}
	return s
}

// classify returns the dedupe key of an input for one target ("" = agreement).
func classify(fmtName, t string, inp []byte) string {
	ro, re := refFor(fmtName, inp)
	res := runTarget(t, inp)
	switch {
	case res.pan != "":
		return "panic:" + normKey(firstLine(res.pan))
	case re == nil && res.err == nil:
		if !bytes.Equal(ro, res.out) {
			return "mismatch"
		}
	case re == nil && res.err != errCap:
		return "rejects_valid:" + normKey(short(res.out, res.err))
	case re != nil && re != errCap && res.err == nil:
		return "accepts_invalid:" + normKey(short(ro, re))
	}
	return ""
}

// minimize: greedy chunk removal preserving the classification key.
func minimize(fmtName, t, in, out string) {
	data, _ := os.ReadFile(in)
	key := classify(fmtName, t, data)
	if key == "" {
		fmt.Println("no divergence")
		os.Exit(1)
	}
	fmt.Println("key:", key, "len", len(data))
	for chunk := len(data) / 2; chunk >= 1; chunk /= 2 {
		for i := 0; i+chunk <= len(data); {
			cand := append(append([]byte(nil), data[:i]...), data[i+chunk:]...)
			if classify(fmtName, t, cand) == key {
				data = cand
			} else {
				i += chunk
			}
		}
	}
	os.WriteFile(out, data, 0o644)
	fmt.Println("minimized to", len(data), "->", out)
}
