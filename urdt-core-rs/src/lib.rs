//! URDT engine subsystem: pattern validation, AST extraction and cross-flavor
//! transpilation. Exposed to Node.js through wasm-bindgen; every export returns
//! a JSON string and never panics on user input.

use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

mod matcher;
mod parse;
mod transpile;

/// Run `pattern` against `target` with JavaScript-style `flags` (i, m, s, x).
/// Returns { flavor, isValid, matches: [{ value, index, groups }], truncated, error? }.
/// `metrics` is added by the Node.js wrapper, which owns the clock.
#[wasm_bindgen]
pub fn match_pattern(pattern: &str, flags: &str, target: &str) -> String {
    let outcome = matcher::match_all(pattern, flags, target);
    to_json(json!({
        "isValid": outcome.is_valid,
        "matches": outcome.matches,
        "truncated": outcome.truncated,
        "error": outcome.error,
    }))
}

fn to_json(value: Value) -> String {
    value.to_string()
}

/// Validate `pattern` and return its AST, or the parse error with its position.
#[wasm_bindgen]
pub fn compile_and_validate(pattern: &str, flavor: &str) -> String {
    if let Err(message) = transpile::check_flavor(flavor) {
        return to_json(json!({
            "flavor": flavor,
            "isValid": false,
            "error": { "message": message, "index": 0 },
        }));
    }

    match parse::analyze(pattern) {
        Ok(ast) => to_json(json!({ "flavor": flavor, "isValid": true, "ast": ast })),
        Err((message, index)) => to_json(json!({
            "flavor": flavor,
            "isValid": false,
            "error": { "message": message, "index": index },
        })),
    }
}

/// Rewrite `pattern` from one flavor's syntax to another.
/// Returns `{ "ok": true, "pattern": ... }` or `{ "ok": false, "error": ... }`.
#[wasm_bindgen]
pub fn transpile_pattern(pattern: &str, from: &str, to: &str) -> String {
    match transpile::transpile_pattern(pattern, from, to) {
        Ok(out) => to_json(json!({ "ok": true, "pattern": out })),
        Err(error) => to_json(json!({ "ok": false, "error": error })),
    }
}
