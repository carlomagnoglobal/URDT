//! Matching runner. Uses the `regex` crate, which runs in guaranteed linear
//! time, so untrusted patterns cannot cause catastrophic backtracking.
//!
//! Timing is not measured here: `Instant::now()` panics on wasm32, so the
//! Node.js side wraps this call and fills in `metrics.executionTimeMs`.

use regex::RegexBuilder;
use serde::Serialize;

/// Upper bound on compiled-automaton memory, per the spec's 10MB cap.
const MEMORY_LIMIT_BYTES: usize = 10 * 1024 * 1024;
/// Stop collecting after this many matches so huge inputs stay bounded.
pub const MAX_MATCHES: usize = 10_000;

#[derive(Serialize, Debug, PartialEq)]
pub struct Match {
    pub value: String,
    /// UTF-16 code-unit offset, so the index lines up with JavaScript strings.
    pub index: usize,
    pub groups: std::collections::BTreeMap<String, Option<String>>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct MatchOutcome {
    #[serde(rename = "isValid")]
    pub is_valid: bool,
    pub matches: Vec<Match>,
    pub truncated: bool,
    pub error: Option<String>,
    /// UTF-16 offset of a syntax error in the pattern, when one is known.
    #[serde(skip)]
    pub error_index: Option<usize>,
}

impl MatchOutcome {
    fn failure(message: String) -> Self {
        Self { is_valid: false, matches: Vec::new(), truncated: false, error: Some(message), error_index: None }
    }
}

/// Flags follow JavaScript letters: i (case-insensitive), m (multiline),
/// s (dot matches newline), x (ignore whitespace). Unknown letters are errors.
pub fn match_all(pattern: &str, flags: &str, target: &str) -> MatchOutcome {
    let mut builder = RegexBuilder::new(pattern);
    builder.size_limit(MEMORY_LIMIT_BYTES).dfa_size_limit(MEMORY_LIMIT_BYTES);

    for flag in flags.chars() {
        match flag {
            'i' => { builder.case_insensitive(true); }
            'm' => { builder.multi_line(true); }
            's' => { builder.dot_matches_new_line(true); }
            'x' => { builder.ignore_whitespace(true); }
            other => return MatchOutcome::failure(format!("unsupported flag '{other}'")),
        }
    }

    let regex = match builder.build() {
        Ok(re) => re,
        Err(err) => {
            let mut outcome = MatchOutcome::failure(err.to_string());
            outcome.error_index = syntax_error_index(pattern, flags);
            return outcome;
        }
    };

    let names: Vec<String> = regex.capture_names().flatten().map(str::to_string).collect();
    let mut matches = Vec::new();
    let mut truncated = false;

    for caps in regex.captures_iter(target) {
        if matches.len() == MAX_MATCHES {
            truncated = true;
            break;
        }
        let whole = match caps.get(0) {
            Some(m) => m,
            None => continue,
        };
        let groups = names
            .iter()
            .map(|name| (name.clone(), caps.name(name).map(|m| m.as_str().to_string())))
            .collect();
        matches.push(Match {
            value: whole.as_str().to_string(),
            index: target.get(..whole.start()).map_or(0, |s| s.encode_utf16().count()),
            groups,
        });
    }

    MatchOutcome { is_valid: true, matches, truncated, error: None, error_index: None }
}

/// Where a pattern fails to parse, as a UTF-16 offset. The regex crate only
/// reports errors as text, so re-parse with regex-syntax (which it uses
/// internally) to get the span. `None` for errors with no position, such as a
/// pattern that compiles to more than the memory limit.
fn syntax_error_index(pattern: &str, flags: &str) -> Option<usize> {
    let mut parser = regex_syntax::ParserBuilder::new();
    parser
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .ignore_whitespace(flags.contains('x'));
    let byte_offset = match parser.build().parse(pattern) {
        Ok(_) => return None,
        Err(regex_syntax::Error::Parse(e)) => e.span().start.offset,
        Err(regex_syntax::Error::Translate(e)) => e.span().start.offset,
        Err(_) => return None,
    };
    pattern.get(..byte_offset).map(|prefix| prefix.encode_utf16().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_all_matches_with_indexes() {
        let out = match_all(r"\d+", "", "a1 bb22 c333");
        assert!(out.is_valid);
        let values: Vec<&str> = out.matches.iter().map(|m| m.value.as_str()).collect();
        assert_eq!(values, ["1", "22", "333"]);
        assert_eq!(out.matches[1].index, 5);
    }

    #[test]
    fn named_groups_are_reported_and_missing_ones_are_none() {
        let out = match_all(r"(?P<k>a)|(?P<v>b)", "", "a");
        assert_eq!(out.matches[0].groups["k"], Some("a".to_string()));
        assert_eq!(out.matches[0].groups["v"], None);
    }

    #[test]
    fn index_counts_utf16_units() {
        // U+1F600 takes two UTF-16 code units, so "b" starts at index 3.
        let out = match_all("b", "", "\u{1F600}b");
        assert_eq!(out.matches[0].index, 2);
    }

    #[test]
    fn flags_are_applied() {
        assert_eq!(match_all("abc", "i", "ABC").matches.len(), 1);
        assert_eq!(match_all("^b", "", "a\nb").matches.len(), 0);
        assert_eq!(match_all("^b", "m", "a\nb").matches.len(), 1);
    }

    #[test]
    fn unknown_flag_is_rejected() {
        let out = match_all("a", "q", "a");
        assert!(!out.is_valid);
        assert!(out.error.unwrap_or_default().contains("'q'"));
    }

    #[test]
    fn invalid_pattern_is_reported_not_panicked() {
        let out = match_all("(ab", "", "ab");
        assert!(!out.is_valid);
        assert!(out.error.is_some());
    }

    #[test]
    fn syntax_errors_report_their_utf16_position() {
        assert_eq!(match_all("ab(cd", "", "x").error_index, Some(2));
        assert_eq!(match_all("a)b", "", "x").error_index, Some(1));
        // The emoji is two UTF-16 units, so the group starts at 4, not at its byte offset 6.
        assert_eq!(match_all("😀ab(cd", "", "x").error_index, Some(4));
        assert_eq!(match_all("(a)\\1", "", "x").error_index, Some(3));
        assert_eq!(match_all("ok", "", "x").error_index, None);
    }

    #[test]
    fn oversized_automaton_fails_cleanly() {
        // A counted repetition far beyond the 10MB budget must come back as an error, not a panic.
        let out = match_all(r"(\w{1000}){1000}", "", "x");
        assert!(!out.is_valid);
        assert!(out.error.is_some());
    }
}
