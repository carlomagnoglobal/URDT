//! URDT engine subsystem: universal parsing, per-flavor feature checks,
//! cross-flavor transpilation and a linear-time matcher. Exposed to Node.js
//! through wasm-bindgen; every export returns a JSON string and never panics
//! on user input.

use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

mod explain;
mod features;
mod matcher;
mod semantics;
mod syntax;
mod transpile;

use features::{Feature, Support};

fn to_json(value: Value) -> String {
    value.to_string()
}

/// Run `pattern` against `target` with JavaScript-style `flags` (i, m, s, x).
/// Returns { isValid, matches: [{ value, index, groups }], truncated, error }.
/// `metrics` is added by the Node.js wrapper, which owns the clock.
#[wasm_bindgen]
pub fn match_pattern(pattern: &str, flags: &str, target: &str) -> String {
    let outcome = matcher::match_all(pattern, flags, target);
    to_json(json!({
        "isValid": outcome.is_valid,
        "matches": outcome.matches,
        "truncated": outcome.truncated,
        "error": outcome.error,
        "errorIndex": outcome.error_index,
    }))
}

/// Spec entry point: `analyze_pattern` with no flags.
#[wasm_bindgen]
pub fn compile_and_validate(pattern: &str, flavor: &str) -> String {
    analyze_pattern(pattern, flavor, "")
}

/// Parse `pattern` with the universal parser and check its features against
/// `flavor`. This is a static check: the flavor's real engine stays the final
/// word (see validatePattern in the Node orchestrator).
///
/// Returns `{ flavor, isValid, error, ast, features, warnings, groups }`:
/// - `error`: the syntax error, or the first feature `flavor` rejects, with a
///   UTF-16 `index`.
/// - `warnings`: every rejected feature, plus features `flavor` accepts with a
///   different meaning (these do not make the pattern invalid).
#[wasm_bindgen]
pub fn analyze_pattern(pattern: &str, flavor: &str, flags: &str) -> String {
    if let Err(message) = transpile::check_flavor(flavor) {
        return to_json(json!({
            "flavor": flavor,
            "isValid": false,
            "error": { "message": message, "index": 0 },
            "ast": null,
            "features": [],
            "warnings": [],
        }));
    }

    let parsed = match syntax::parse_for(pattern, flavor, flags.contains('x')) {
        Ok(parsed) => parsed,
        Err(err) => {
            return to_json(json!({
                "flavor": flavor,
                "isValid": false,
                "error": { "message": err.message, "index": err.index },
                "ast": null,
                "features": [],
                "warnings": [],
            }));
        }
    };

    let mut warnings = Vec::new();
    let mut error = Value::Null;
    for (feature, span) in &parsed.features {
        let described = feature.describe();
        let (support, message) = match features::support(flavor, *feature) {
            Some(Support::Rejected) => ("rejected", format!("{described} is not supported by {flavor}")),
            Some(Support::DifferentMeaning) => (
                "different_meaning",
                format!("{flavor} accepts {described} but gives it a different meaning"),
            ),
            _ => continue,
        };
        if support == "rejected" && error.is_null() {
            error = json!({ "message": message, "index": span[0] });
        }
        warnings.push(json!({ "feature": feature, "support": support, "message": message, "span": span }));
    }

    let mut used: Vec<Feature> = parsed.features.iter().map(|(f, _)| *f).collect();
    used.sort();
    used.dedup();

    to_json(json!({
        "flavor": flavor,
        "isValid": error.is_null(),
        "error": error,
        "ast": parsed.ast,
        "features": used,
        "warnings": warnings,
        "groups": parsed.groups,
    }))
}

/// The measured feature-support table for every flavor.
#[wasm_bindgen]
pub fn feature_support() -> String {
    to_json(features::matrix_json())
}

/// Explain `pattern` as `flavor` reads it, part by part, with notes on where
/// other flavors differ. Returns `{ ok: true, pattern, flavor, flags, parts }`
/// or `{ ok: false, error: { message, index } }`.
#[wasm_bindgen]
pub fn explain_pattern(pattern: &str, flavor: &str, flags: &str) -> String {
    match explain::explain(pattern, flavor, flags) {
        Ok(explanation) => {
            let mut value = json!(explanation);
            value["ok"] = json!(true);
            to_json(value)
        }
        Err((message, index)) => to_json(json!({ "ok": false, "error": { "message": message, "index": index } })),
    }
}

/// What the same syntax means in each flavor where they differ (measured).
#[wasm_bindgen]
pub fn semantics_table() -> String {
    to_json(semantics::table_json())
}

/// Translate `pattern` from one flavor to another, keeping its meaning under
/// the runtime `flags` (i, m, s, x) both will run with.
/// Returns `{ ok: true, pattern, rewrites, warnings }` or `{ ok: false, error }`.
#[wasm_bindgen]
pub fn transpile_pattern(pattern: &str, from: &str, to: &str, flags: &str) -> String {
    match transpile::translate(pattern, from, to, flags) {
        Ok(out) => to_json(json!({
            "ok": true,
            "pattern": out.pattern,
            "flags": out.flags,
            "rewrites": out.rewrites,
            "groupNames": out.group_names,
            "warnings": out.warnings,
        })),
        Err(error) => to_json(json!({ "ok": false, "error": error })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyze(pattern: &str, flavor: &str) -> Value {
        serde_json::from_str(&analyze_pattern(pattern, flavor, "")).unwrap()
    }

    #[test]
    fn pcre2_accepts_what_the_old_parser_rejected() {
        for p in ["(?<=a)b", "(a)\\1", "a++", "a\\Kb", "(a)?(?(1)b|c)"] {
            assert_eq!(analyze(p, "pcre2")["isValid"], true, "{p}");
        }
    }

    #[test]
    fn rejected_features_invalidate_with_their_position() {
        let go = analyze("x(?<=a)b", "go");
        assert_eq!(go["isValid"], false);
        assert_eq!(go["error"]["index"], 1);
        assert!(go["error"]["message"].as_str().unwrap().contains("lookbehind"));

        let rust = analyze("(a)\\1", "rust");
        assert_eq!(rust["error"]["index"], 3);
    }

    #[test]
    fn different_meanings_warn_without_invalidating() {
        let js = analyze("\\Aa", "javascript");
        assert_eq!(js["isValid"], true);
        assert_eq!(js["warnings"][0]["support"], "different_meaning");
        assert_eq!(js["features"], json!(["start_of_text"]));
    }

    #[test]
    fn syntax_errors_and_unknown_flavors_are_reported() {
        let bad = analyze("(ab", "pcre2");
        assert_eq!(bad["isValid"], false);
        assert_eq!(bad["error"]["index"], 0);
        assert_eq!(analyze("a", "cobol")["isValid"], false);
    }

    #[test]
    fn x_flag_turns_on_extended_parsing() {
        let v: Value = serde_json::from_str(&analyze_pattern("a b", "pcre2", "x")).unwrap();
        assert_eq!(v["ast"]["type"], "Concat");
        assert_eq!(v["ast"]["value"].as_array().unwrap().len(), 2);
    }
}
