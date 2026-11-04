//! Which syntax features each flavor supports.
//!
//! The table is measured, not assumed. Every cell was produced by running a
//! probe pattern on that flavor's real engine
//! (urdt-node-orchestrator/tests/feature-probes.js), and
//! tests/features.test.js re-checks every cell against the engines on each run.
//!
//! Measured on: Node 22 (V8), PCRE2 10.45, Perl 5.38, Python 3.13, .NET 8,
//! Java 21, Ruby 3.3 (Onigmo), Go 1.24 (RE2), Rust regex 1.x, POSIX ERE (musl),
//! C++ std::regex (libstdc++, GCC 13), ICU 74, Emacs 29.

use crate::transpile::FLAVORS;
use serde::Serialize;
use serde_json::{json, Map, Value};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Lookahead,
    Lookbehind,
    Backreference,
    NamedGroupAngle,
    NamedGroupPython,
    NamedGroupQuote,
    NamedBackreference,
    PythonNamedBackreference,
    AtomicGroup,
    PossessiveQuantifier,
    Conditional,
    KeepOut,
    InlineFlags,
    ScopedFlags,
    StartOfText,
    EndOfText,
    EndOfTextBeforeNewline,
    UnicodeProperty,
    Recursion,
    ContinueAnchor,
    CommentGroup,
    QuoteMeta,
    PosixClass,
    HorizontalSpace,
    VerticalSpace,
    Linebreak,
    RelativeBackreference,
    RubyRelativeBackreference,
    AssertionConditional,
    OnigurumaSubroutine,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Supported,
    Rejected,
    /// The engine accepts the syntax but reads it differently, for example
    /// JavaScript reading `\A` as a literal "A".
    DifferentMeaning,
}

impl Feature {
    pub fn describe(self) -> &'static str {
        match self {
            Feature::Lookahead => "lookahead (?=…)",
            Feature::Lookbehind => "lookbehind (?<=…)",
            Feature::Backreference => "backreference \\1",
            Feature::NamedGroupAngle => "named group (?<name>…)",
            Feature::NamedGroupPython => "named group (?P<name>…)",
            Feature::NamedGroupQuote => "named group (?'name'…)",
            Feature::NamedBackreference => "named backreference \\k<name>",
            Feature::PythonNamedBackreference => "named backreference (?P=name)",
            Feature::AtomicGroup => "atomic group (?>…)",
            Feature::PossessiveQuantifier => "possessive quantifier such as a++",
            Feature::Conditional => "conditional (?(…)…|…)",
            Feature::KeepOut => "match-start reset \\K",
            Feature::InlineFlags => "inline flags (?i)",
            Feature::ScopedFlags => "scoped flags (?i:…)",
            Feature::StartOfText => "start-of-text anchor \\A",
            Feature::EndOfText => "end-of-text anchor \\z",
            Feature::EndOfTextBeforeNewline => "end anchor \\Z (before a final newline)",
            Feature::UnicodeProperty => "Unicode property \\p{…}",
            Feature::Recursion => "recursion or subroutine call",
            Feature::ContinueAnchor => "continuation anchor \\G",
            Feature::CommentGroup => "comment group (?#…)",
            Feature::QuoteMeta => "quoted literal \\Q…\\E",
            Feature::PosixClass => "POSIX class such as [:alpha:]",
            Feature::HorizontalSpace => "horizontal whitespace \\h",
            Feature::VerticalSpace => "vertical whitespace \\v",
            Feature::Linebreak => "line break \\R",
            Feature::RelativeBackreference => "relative backreference \\g{-1}",
            Feature::RubyRelativeBackreference => "relative backreference \\k<-1>",
            Feature::AssertionConditional => "conditional on an assertion (?(?=…)…|…)",
            Feature::OnigurumaSubroutine => "subroutine call \\g<name>",
        }
    }
}

// Columns follow FLAVORS: javascript pcre2 perl python .NET java ruby go rust posix cpp icu emacs.
// Emacs is probed in its own spelling where it has one (\(a\)\1, \`, \').
// Y = supported, - = rejected, ~ = accepted with a different meaning.
const TABLE: &[(Feature, &str)] = &[
    (Feature::Lookahead, "YYYYYYY---YY~"),
    (Feature::Lookbehind, "YYYYYYY----Y~"),
    (Feature::Backreference, "YYYYYYY--~YYY"),
    (Feature::NamedGroupAngle, "YYY-YYYYY--Y~"),
    (Feature::NamedGroupPython, "-YYY---YY---~"),
    (Feature::NamedGroupQuote, "-YY-Y-Y-----~"),
    (Feature::NamedBackreference, "YYY-YYY----Y~"),
    (Feature::PythonNamedBackreference, "-YYY--------~"),
    (Feature::AtomicGroup, "-YYYYYY----Y~"),
    (Feature::PossessiveQuantifier, "-YYY-YY-~~~Y~"),
    (Feature::Conditional, "-YYYY-Y-----~"),
    (Feature::KeepOut, "~YY---Y--~~~~"),
    (Feature::InlineFlags, "-YYYYYYYY--Y~"),
    (Feature::ScopedFlags, "-YYYYYYYY--Y~"),
    (Feature::StartOfText, "~YYYYYYYY~~YY"),
    (Feature::EndOfText, "~YY-YYYYY~~YY"),
    (Feature::EndOfTextBeforeNewline, "~YY~YYY--~~Y~"),
    (Feature::UnicodeProperty, "~YY-YYYYY--Y~"),
    (Feature::Recursion, "-YY---------~"),
    (Feature::ContinueAnchor, "~YY-YYY--~~Y~"),
    (Feature::CommentGroup, "-YYYY-Y----Y~"),
    (Feature::QuoteMeta, "~Y~--Y~Y-~~Y~"),
    (Feature::PosixClass, "~YY~~~YYYYYYY"),
    // Ruby reads \h as a hex digit; elsewhere \v is the single vertical-tab character.
    (Feature::HorizontalSpace, "~YY--Y~--~~Y~"),
    (Feature::VerticalSpace, "~YY~~Y~~~~~Y~"),
    (Feature::Linebreak, "~YY--YY--~~Y~"),
    (Feature::RelativeBackreference, "~YY---~-----~"),
    (Feature::RubyRelativeBackreference, "~-----Y--~~-~"),
    (Feature::AssertionConditional, "-YY-Y-------~"),
    (Feature::OnigurumaSubroutine, "~Y----Y--~~~~"),
];

/// How `flavor` treats `feature`, or `None` for an unknown flavor.
pub fn support(flavor: &str, feature: Feature) -> Option<Support> {
    let column = FLAVORS.iter().position(|f| *f == flavor)?;
    let (_, row) = TABLE.iter().find(|(f, _)| *f == feature)?;
    match row.as_bytes().get(column)? {
        b'Y' => Some(Support::Supported),
        b'-' => Some(Support::Rejected),
        b'~' => Some(Support::DifferentMeaning),
        _ => None,
    }
}

fn name(feature: Feature) -> String {
    match serde_json::to_value(feature) {
        Ok(Value::String(s)) => s,
        _ => format!("{feature:?}"),
    }
}

/// The whole table as `{ "flavors": [...], "features": { name: { flavor: support } } }`.
pub fn matrix_json() -> Value {
    let mut features = Map::new();
    for (feature, _) in TABLE {
        let mut row = Map::new();
        for flavor in FLAVORS {
            let cell = support(flavor, *feature).map_or(Value::Null, |s| json!(s));
            row.insert((*flavor).to_string(), cell);
        }
        features.insert(name(*feature), Value::Object(row));
    }
    json!({ "flavors": FLAVORS, "features": features })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_covers_every_flavor() {
        for (feature, row) in TABLE {
            assert_eq!(row.len(), FLAVORS.len(), "{feature:?}");
            assert!(row.bytes().all(|b| matches!(b, b'Y' | b'-' | b'~')), "{feature:?}");
        }
    }

    #[test]
    fn each_feature_appears_once() {
        let mut seen: Vec<Feature> = TABLE.iter().map(|(f, _)| *f).collect();
        seen.sort();
        let before = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), before);
        assert_eq!(seen.len(), 30);
    }

    #[test]
    fn lookups_follow_the_column_order() {
        assert_eq!(support("go", Feature::Lookbehind), Some(Support::Rejected));
        assert_eq!(support("javascript", Feature::StartOfText), Some(Support::DifferentMeaning));
        assert_eq!(support("perl", Feature::Recursion), Some(Support::Supported));
        assert_eq!(support("cobol", Feature::Lookahead), None);
    }
}
