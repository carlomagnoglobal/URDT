//! PCRE2 engine for URDT, run as a persistent helper.
//!
//! Built for WebAssembly (wasm32-wasip1) with the PCRE2 sources bundled in the
//! pcre2-sys crate, and run by Node through WASI (engines/run-wasi.mjs). So every
//! machine runs the same PCRE2 version, and nothing needs installing but Node.
//!
//! Protocol: writes {"ready":true} once started, then reads one JSON request
//! per line on stdin and writes one JSON reply per line on stdout:
//!   {"pattern","flags","target","timeoutMs"} -> {"isValid","error","matches","truncated"}
//!
//! PCRE2 stops runaway matches itself with its built-in match limit
//! ("match limit exceeded"); the orchestrator's watchdog bounds the rest.

use pcre2::bytes::RegexBuilder;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

const MAX_MATCHES: usize = 10_000;

#[derive(Deserialize)]
struct Request {
    pattern: String,
    flags: String,
    target: String,
}

/// `index` is null when there is no pattern position (match-time errors).
fn invalid(message: String, index: Option<usize>) -> Value {
    json!({"isValid": false, "error": {"message": message, "index": index}, "matches": [], "truncated": false})
}

fn handle(req: &Request) -> Value {
    let mut builder = RegexBuilder::new();
    // UTF matching plus Unicode properties, so \w and . behave as in the other engines.
    builder.utf(true).ucp(true);
    for flag in req.flags.chars() {
        match flag {
            'i' => { builder.caseless(true); }
            'm' => { builder.multi_line(true); }
            's' => { builder.dotall(true); }
            'x' => { builder.extended(true); }
            _ => {}
        }
    }

    let regex = match builder.build(&req.pattern) {
        Ok(r) => r,
        // PCRE2 reports a UTF-8 byte offset; convert it to UTF-16 units.
        Err(e) => {
            let index = e.offset().map(|bytes| {
                String::from_utf8_lossy(&req.pattern.as_bytes()[..bytes.min(req.pattern.len())])
                    .encode_utf16()
                    .count()
            });
            return invalid(e.to_string(), index);
        }
    };

    let names: Vec<String> = regex.capture_names().iter().flatten().cloned().collect();
    let mut matches: Vec<Value> = Vec::new();
    let mut truncated = false;

    for captures in regex.captures_iter(req.target.as_bytes()) {
        if matches.len() == MAX_MATCHES {
            truncated = true;
            break;
        }
        let captures = match captures {
            Ok(c) => c,
            // Includes "match limit exceeded" on catastrophic backtracking.
            Err(e) => return invalid(e.to_string(), None),
        };
        let whole = match captures.get(0) {
            Some(m) => m,
            None => continue,
        };
        // PCRE2 reports byte offsets into UTF-8; convert to UTF-16 units for JS parity.
        let as_text = |m: &pcre2::bytes::Match| String::from_utf8_lossy(m.as_bytes()).into_owned();
        let prefix = String::from_utf8_lossy(&req.target.as_bytes()[..whole.start()]).into_owned();
        let utf16_index = prefix.encode_utf16().count();
        let mut groups = serde_json::Map::new();
        for name in &names {
            let value = captures.name(name).map(|m| Value::String(as_text(&m))).unwrap_or(Value::Null);
            groups.insert(name.clone(), value);
        }
        matches.push(json!({"value": as_text(&whole), "index": utf16_index, "groups": groups}));
    }

    json!({"isValid": true, "error": null, "matches": matches, "truncated": truncated})
}

fn main() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut emit = |value: Value| -> io::Result<()> {
        writeln!(out, "{value}")?;
        out.flush()
    };

    let (major, minor) = pcre2::version();
    if emit(json!({"ready": true, "version": format!("PCRE2 {major}.{minor}")})).is_err() {
        return;
    }
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Request>(&line) {
            Ok(req) => handle(&req),
            Err(e) => invalid(format!("helper error: {e}"), None),
        };
        if emit(reply).is_err() {
            return; // the orchestrator went away
        }
    }
}
