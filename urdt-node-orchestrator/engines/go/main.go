// Go (RE2, package regexp) engine for URDT.
// Reads one JSON request on stdin, writes one JSON reply on stdout.
// Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}
// RE2 is linear-time: no backreferences, no lookarounds, no extended (x) mode.
package main

import (
	"encoding/json"
	"io"
	"os"
	"regexp"
	"strings"
	"unicode/utf16"
)

const maxMatches = 10000

type request struct {
	Pattern string `json:"pattern"`
	Flags   string `json:"flags"`
	Target  string `json:"target"`
}

type errorBody struct {
	Message string `json:"message"`
	Index   int    `json:"index"`
}

type match struct {
	Value  string             `json:"value"`
	Index  int                `json:"index"`
	Groups map[string]*string `json:"groups"`
}

type reply struct {
	IsValid   bool        `json:"isValid"`
	Error     *errorBody  `json:"error"`
	Matches   []match     `json:"matches"`
	Truncated bool        `json:"truncated"`
}

func emit(r reply) {
	out, _ := json.Marshal(r)
	os.Stdout.Write(out)
}

func main() {
	raw, err := io.ReadAll(os.Stdin)
	var req request
	if err == nil {
		err = json.Unmarshal(raw, &req)
	}
	if err != nil {
		emit(reply{Error: &errorBody{Message: err.Error()}, Matches: []match{}})
		return
	}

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
		emit(reply{Error: &errorBody{Message: err.Error()}, Matches: []match{}})
		return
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

	emit(reply{IsValid: true, Matches: matches, Truncated: truncated})
}
