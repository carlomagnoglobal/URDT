//! POSIX ERE engine for URDT, run as a persistent helper.
//!
//! Calls regcomp/regexec with REG_EXTENDED from wasi-libc, which is musl's
//! engine. Built for WebAssembly (wasm32-wasip1) and run by Node through WASI
//! (engines/run-wasi.mjs), so every machine runs the same engine. The locale
//! is C.UTF-8, so `.` and brackets see characters, not bytes.
//!
//! Flags: i is REG_ICASE. m is REG_NEWLINE: ^ and $ match at line breaks, and
//! . and [^…] stop matching \n. Without m, . matches \n too. POSIX has no s or x.
//!
//! Protocol: writes {"ready":true} once started, then reads one JSON request
//! per line on stdin and writes one JSON reply per line on stdout:
//!   {"pattern","flags","target","timeoutMs","groupNames"?} -> {"isValid","error","matches","truncated"}
//! POSIX has no named groups. `groupNames` (from the translator) names group
//! 1, 2, … so results report them like every other flavor; null skips a group.

use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::io::{self, BufRead, Write};
use std::os::raw::{c_char, c_int, c_void};

const MAX_MATCHES: usize = 10_000;
const REG_EXTENDED: c_int = 1;
const REG_ICASE: c_int = 2;
const REG_NEWLINE: c_int = 4;
const REG_NOTBOL: c_int = 1;
const REG_NOMATCH: c_int = 1;
const LC_CTYPE: c_int = 0;

/// wasi-libc's regex_t (regex.h); only re_nsub is read.
#[repr(C)]
struct RegexT {
    re_nsub: usize,
    opaque: *mut c_void,
    padding: [*mut c_void; 4],
    nsub2: usize,
    padding2: c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RegMatch {
    rm_so: i32,
    rm_eo: i32,
}

extern "C" {
    fn regcomp(preg: *mut RegexT, pattern: *const c_char, cflags: c_int) -> c_int;
    fn regexec(preg: *const RegexT, string: *const c_char, nmatch: usize, pmatch: *mut RegMatch, eflags: c_int) -> c_int;
    fn regerror(errcode: c_int, preg: *const RegexT, errbuf: *mut c_char, size: usize) -> usize;
    fn regfree(preg: *mut RegexT);
    fn setlocale(category: c_int, locale: *const c_char) -> *const c_char;
}

#[derive(Deserialize)]
struct Request {
    pattern: String,
    flags: String,
    target: String,
    #[serde(default, rename = "groupNames")]
    group_names: Vec<Option<String>>,
}

fn invalid(message: String) -> Value {
    json!({"isValid": false, "error": {"message": message, "index": null}, "matches": [], "truncated": false})
}

/// A compiled pattern, freed on drop.
struct Compiled(RegexT);

impl Drop for Compiled {
    fn drop(&mut self) {
        // SAFETY: regcomp succeeded on this value, so regfree is its matching release.
        unsafe { regfree(&mut self.0) }
    }
}

fn message(code: c_int, regex: &RegexT) -> String {
    let mut buf = [0 as c_char; 256];
    // SAFETY: buf is writable for its full length, and regerror NUL-terminates within it.
    unsafe {
        regerror(code, regex, buf.as_mut_ptr(), buf.len());
        CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
    }
}

fn compile(pattern: &str, flags: &str) -> Result<Compiled, String> {
    let c_pattern = CString::new(pattern).map_err(|_| "POSIX patterns cannot contain a NUL character".to_string())?;
    let mut cflags = REG_EXTENDED;
    for flag in flags.chars() {
        match flag {
            'i' => cflags |= REG_ICASE,
            'm' => cflags |= REG_NEWLINE,
            _ => {}
        }
    }
    // SAFETY: regex_t is plain data that regcomp initialises; zeroed is a valid start.
    let mut regex: RegexT = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are valid for the call; c_pattern is NUL-terminated.
    let code = unsafe { regcomp(&mut regex, c_pattern.as_ptr(), cflags) };
    if code != 0 {
        return Err(message(code, &regex));
    }
    Ok(Compiled(regex))
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn handle(req: &Request) -> Value {
    let compiled = match compile(&req.pattern, &req.flags) {
        Ok(c) => c,
        Err(e) => return invalid(e),
    };
    let Ok(c_target) = CString::new(req.target.as_str()) else {
        return invalid("POSIX regexec cannot search text containing a NUL character".to_string());
    };
    let multiline = req.flags.contains('m');
    let bytes = req.target.as_bytes();
    let mut slots = vec![RegMatch { rm_so: -1, rm_eo: -1 }; compiled.0.re_nsub + 1];
    let mut matches = Vec::new();
    let mut truncated = false;
    let mut start = 0usize; // byte offset where the next search begins

    while start <= bytes.len() {
        if matches.len() == MAX_MATCHES {
            truncated = true;
            break;
        }
        // ^ may match at `start` only at the true start, or after a newline under m.
        let at_line_start = start == 0 || (multiline && bytes[start - 1] == b'\n');
        let eflags = if at_line_start { 0 } else { REG_NOTBOL };
        // SAFETY: the pointer stays inside c_target (start <= len, and the string is
        // NUL-terminated); slots holds re_nsub + 1 entries, as passed.
        let code = unsafe {
            regexec(&compiled.0, c_target.as_ptr().add(start), slots.len(), slots.as_mut_ptr(), eflags)
        };
        if code == REG_NOMATCH {
            break;
        }
        if code != 0 {
            return invalid(message(code, &compiled.0));
        }
        let whole = slots[0];
        let (from, to) = (start + whole.rm_so as usize, start + whole.rm_eo as usize);
        let value = &req.target[from..to];
        let mut groups = serde_json::Map::new();
        for (i, name) in req.group_names.iter().enumerate() {
            let Some(name) = name else { continue };
            let slot = slots.get(i + 1).copied().unwrap_or(RegMatch { rm_so: -1, rm_eo: -1 });
            let text = if slot.rm_so < 0 {
                Value::Null
            } else {
                Value::String(req.target[start + slot.rm_so as usize..start + slot.rm_eo as usize].to_string())
            };
            groups.insert(name.clone(), text);
        }
        matches.push(json!({"value": value, "index": utf16_len(&req.target[..from]), "groups": groups}));
        // After an empty match, step over one whole character.
        start = if to > from {
            to
        } else {
            match req.target[to..].chars().next() {
                Some(c) => to + c.len_utf8(),
                None => break,
            }
        };
    }
    json!({"isValid": true, "error": null, "matches": matches, "truncated": truncated})
}

fn main() {
    // SAFETY: a static NUL-terminated locale name.
    unsafe { setlocale(LC_CTYPE, c"C.UTF-8".as_ptr()) };
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let mut emit = |value: Value| -> io::Result<()> {
        writeln!(out, "{value}")?;
        out.flush()
    };
    if emit(json!({"ready": true, "version": "musl POSIX ERE"})).is_err() {
        return;
    }
    for line in io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Request>(&line) {
            Ok(req) => handle(&req),
            Err(e) => invalid(format!("helper error: {e}")),
        };
        if emit(reply).is_err() {
            return; // the orchestrator went away
        }
    }
}
