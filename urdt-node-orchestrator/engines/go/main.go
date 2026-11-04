// Go (RE2, package regexp) engine for URDT, run as a persistent helper.
// Built as WebAssembly (GOOS=wasip1) and run by Node through WASI
// (engines/run-wasi.mjs), so every machine runs the same Go regexp.
//
// Protocol: writes {"ready":true} once started, then reads one JSON request per
// line on stdin and writes one JSON reply per line on stdout:
//   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
// RE2 is linear-time: no backreferences, no lookarounds, no extended (x) mode.
// It cannot backtrack catastrophically; the orchestrator's watchdog still
// bounds it like every other helper.
package main

import (
	"bufio"
	"encoding/json"
	"io"
	"os"
	"regexp"
	"runtime"
	"strings"
	"syscall"
	"unicode/utf16"
)

const maxMatches = 10000

type request struct {
	Pattern string `json:"pattern"`
	Flags   string `json:"flags"`
	Target  string `json:"target"`
}

// Index is always null: Go's regexp reports no error position.
type errorBody struct {
	Message string `json:"message"`
	Index   *int   `json:"index"`
}

type match struct {
	Value  string             `json:"value"`
	Index  int                `json:"index"`
	Groups map[string]*string `json:"groups"`
}

type reply struct {
	IsValid   bool       `json:"isValid"`
	Error     *errorBody `json:"error"`
	Matches   []match    `json:"matches"`
	Truncated bool       `json:"truncated"`
}

func invalid(message string) reply {
	return reply{Error: &errorBody{Message: message}, Matches: []match{}}
}

func handle(req request) reply {
	// Only i, m, s survive into the inline flag group; the pattern is never edited.
	var flags strings.Builder
	for _, f := range req.Flags {
		if strings.ContainsRune("ims", f) {
			flags.WriteRune(f)
		}
	}
	source := req.Pattern
	if flags.Len() > 0 {
		source = "(?" + flags.String() + ")" + req.Pattern
	}

	re, err := regexp.Compile(source)
	if err != nil {
		return invalid(err.Error())
	}

	locs := re.FindAllStringSubmatchIndex(req.Target, maxMatches+1)
	truncated := len(locs) > maxMatches
	if truncated {
		locs = locs[:maxMatches]
	}

	names := re.SubexpNames()
	matches := []match{}
	for _, loc := range locs {
		// Go reports byte offsets; convert to UTF-16 code units for JavaScript parity.
		index := len(utf16.Encode([]rune(req.Target[:loc[0]])))
		groups := map[string]*string{}
		for i := 1; i < len(names); i++ {
			if names[i] == "" {
				continue
			}
			if loc[2*i] < 0 {
				groups[names[i]] = nil
			} else {
				s := req.Target[loc[2*i]:loc[2*i+1]]
				groups[names[i]] = &s
			}
		}
		matches = append(matches, match{Value: req.Target[loc[0]:loc[1]], Index: index, Groups: groups})
	}
	return reply{IsValid: true, Matches: matches, Truncated: truncated}
}

func main() {
	// Go's wasip1 runtime marks stdin nonblocking at startup. Under Node's WASI
	// a read with nothing waiting then looks like end of input, and the helper
	// would exit between requests. Blocking reads wait for the next line.
	syscall.SetNonblock(0, false)
	in := bufio.NewReader(os.Stdin)
	out := bufio.NewWriter(os.Stdout)
	write := func(v any) {
		data, _ := json.Marshal(v)
		out.Write(data)
		out.WriteByte('\n')
		out.Flush()
	}

	// The Go version decides regexp behavior, so name it (runtime.Version, e.g. go1.24.7).
	write(map[string]any{"ready": true, "version": "Go " + strings.TrimPrefix(runtime.Version(), "go")})
	for {
		// ReadString has no line-length limit, unlike bufio.Scanner.
		line, err := in.ReadString('\n')
		if strings.TrimSpace(line) != "" {
			var req request
			if jsonErr := json.Unmarshal([]byte(line), &req); jsonErr != nil {
				write(invalid("helper error: " + jsonErr.Error()))
			} else {
				write(handle(req))
			}
		}
		if err == io.EOF {
			return
		}
		if err != nil {
			return
		}
	}
}
