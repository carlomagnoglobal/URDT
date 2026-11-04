//! Universal AST parser: turns a pattern into a uniform JSON tree.
//!
//! Parsing uses `regex-syntax`, which is linear-time and never panics on
//! untrusted input. Errors are returned as data, never raised.

use regex_syntax::ast::{parse::Parser, Ast, GroupKind, RepetitionKind, RepetitionRange};
use serde_json::{json, Value};

/// A parse failure: human message plus the byte offset where it happened.
pub type ParseFailure = (String, usize);

/// Parse `pattern` and return its JSON AST, or the failure location.
pub fn analyze(pattern: &str) -> Result<Value, ParseFailure> {
    match Parser::new().parse(pattern) {
        Ok(ast) => Ok(ast_to_json(&ast, pattern)),
        Err(err) => Err((err.kind().to_string(), err.span().start.offset)),
    }
}

fn ast_to_json(ast: &Ast, pattern: &str) -> Value {
    let span = ast.span();
    let (start, end) = (span.start.offset, span.end.offset);

    match ast {
        Ast::Empty(_) => json!({ "type": "Empty", "span": [start, end] }),
        Ast::Literal(lit) => json!({ "type": "Literal", "value": lit.c.to_string(), "span": [start, end] }),
        Ast::Dot(_) => json!({ "type": "Dot", "span": [start, end] }),
        Ast::Assertion(a) => json!({ "type": "Assertion", "value": format!("{:?}", a.kind), "span": [start, end] }),
        Ast::Flags(_) => json!({ "type": "Flags", "span": [start, end] }),
        Ast::ClassUnicode(_) | Ast::ClassPerl(_) | Ast::ClassBracketed(_) => json!({
            "type": "Class",
            "text": pattern.get(start..end).unwrap_or(""),
            "span": [start, end],
        }),
        Ast::Repetition(rep) => {
            let (min, max) = repetition_bounds(&rep.op.kind);
            json!({
                "type": "Repetition",
                "min": min,
                "max": max,
                "greedy": rep.greedy,
                "inner": ast_to_json(&rep.ast, pattern),
                "span": [start, end],
            })
        }
        Ast::Group(group) => {
            let (kind, index, name) = match &group.kind {
                GroupKind::CaptureIndex(i) => ("capture", Some(*i), None),
                GroupKind::CaptureName { name, .. } => ("capture", Some(name.index), Some(name.name.clone())),
                GroupKind::NonCapturing(_) => ("non-capturing", None, None),
            };
            json!({
                "type": "Group",
                "kind": kind,
                "index": index,
                "name": name,
                "inner": ast_to_json(&group.ast, pattern),
                "span": [start, end],
            })
        }
        Ast::Alternation(alt) => json!({
            "type": "Alternation",
            "branches": alt.asts.iter().map(|a| ast_to_json(a, pattern)).collect::<Vec<_>>(),
            "span": [start, end],
        }),
        Ast::Concat(concat) => json!({
            "type": "Concat",
            "items": concat.asts.iter().map(|a| ast_to_json(a, pattern)).collect::<Vec<_>>(),
            "span": [start, end],
        }),
    }
}

/// Map a repetition operator to `(min, max)`; `max = None` means unbounded.
fn repetition_bounds(kind: &RepetitionKind) -> (u32, Option<u32>) {
    match kind {
        RepetitionKind::ZeroOrOne => (0, Some(1)),
        RepetitionKind::ZeroOrMore => (0, None),
        RepetitionKind::OneOrMore => (1, None),
        RepetitionKind::Range(RepetitionRange::Exactly(n)) => (*n, Some(*n)),
        RepetitionKind::Range(RepetitionRange::AtLeast(n)) => (*n, None),
        RepetitionKind::Range(RepetitionRange::Bounded(m, n)) => (*m, Some(*n)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_pattern_produces_tree() {
        let tree = analyze("a(b)+").expect("valid pattern");
        assert_eq!(tree["type"], "Concat");
        assert_eq!(tree["items"][1]["type"], "Repetition");
        assert_eq!(tree["items"][1]["min"], 1);
        assert_eq!(tree["items"][1]["max"], Value::Null);
    }

    #[test]
    fn named_group_is_recorded() {
        let tree = analyze("(?P<year>\\d{4})").expect("valid pattern");
        assert_eq!(tree["type"], "Group");
        assert_eq!(tree["name"], "year");
        assert_eq!(tree["index"], 1);
    }

    #[test]
    fn unclosed_group_reports_position() {
        let (message, index) = analyze("(ab").expect_err("must fail");
        assert!(!message.is_empty());
        assert_eq!(index, 0);
    }

    #[test]
    fn never_panics_on_hostile_input() {
        for p in ["", "[", "\\", "(?<=x", "a{99999999999}", "((((("] {
            let _ = analyze(p);
        }
    }
}
