//! PCRE2 engine for URDT. Reads one JSON request on stdin, writes one JSON reply.
//! Protocol: {"pattern","flags","target"} -> {"isValid","error","matches","truncated"}

use pcre2::bytes::RegexBuilder;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Read};

const MAX_MATCHES: usize = 10_000;

#[derive(Deserialize)]
struct Request {
    pattern: String,
    flags: String,
    target: String,
}

fn reply(value: Value) {
    println!("{value}");
}

fn main() {
    let mut input = String::new();
    if io::stdin().read_to_string(&mut input).is_err() {
        reply(json!({"isValid": false, "error": {"message": "unreadable stdin", "index": 0}, "matches": [], "truncated": false}));
        return;
    }
    let req: Request = match serde_json::from_str(&input) {
        Ok(r) => r,
        Err(e) => {
            reply(json!({"isValid": false, "error": {"message": e.to_string(), "index": 0}, "matches": [], "truncated": false}));
            return;
        }
    };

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
        Err(e) => {
            let index = e.offset().unwrap_or(0);
            reply(json!({"isValid": false, "error": {"message": e.to_string(), "index": index}, "matches": [], "truncated": false}));
            return;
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
            Err(e) => {
                reply(json!({"isValid": false, "error": {"message": e.to_string(), "index": 0}, "matches": [], "truncated": false}));
                return;
            }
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

    reply(json!({"isValid": true, "error": null, "matches": matches, "truncated": truncated}));
}
