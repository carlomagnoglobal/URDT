//! What the same syntax *means* in each flavor, where flavors disagree.
//!
//! Like the feature table, these values are measured on the real engines, and
//! urdt-node-orchestrator/tests/semantics.test.js re-checks every one on each
//! run. The transpiler uses them to keep a pattern's meaning, not just its
//! spelling, when it moves between flavors.

use crate::transpile::FLAVORS;
use serde::Serialize;
use serde_json::{json, Map, Value};

/// What `\s` matches.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Space {
    /// Unicode White_Space, including U+0085 and U+00A0.
    Unicode,
    /// JavaScript's set: Unicode spaces such as U+00A0, but not U+0085.
    #[serde(rename = "javascript")]
    JavaScript,
    /// Only ASCII whitespace; the members are listed.
    Ascii(&'static str),
    /// musl's iswspace: ASCII whitespace, U+0085 and other Unicode spaces,
    /// but not the no-break spaces (U+00A0).
    Posix,
    /// glibc's iswspace: ASCII whitespace and Unicode spaces such as U+2028 and
    /// U+3000, but neither U+0085 nor the no-break spaces.
    Glibc,
    /// Emacs's whitespace syntax (standard syntax table): tab, newline, form
    /// feed, carriage return, space, U+00A0 and U+3000; not the vertical tab or U+0085.
    Emacs,
}

#[derive(Serialize, Clone, Copy, Debug)]
pub struct Semantics {
    /// Without `m`, `$` also matches just before a final `\n`.
    pub dollar_before_final_newline: bool,
    /// `^` and `$` always match at line breaks (Ruby).
    pub anchors_always_multiline: bool,
    pub unicode_digit: bool,
    pub unicode_word: bool,
    pub space: Space,
    /// Characters `.` does not match without `s`.
    pub dot_excludes: &'static str,
    /// `[[:alpha:]]` and friends cover Unicode, not just ASCII.
    pub posix_unicode: bool,
    /// Numbered groups count unnamed groups first, then named ones (.NET).
    pub unnamed_groups_numbered_first: bool,
    /// When a pattern has named groups, plain `(…)` does not capture (Ruby).
    pub named_groups_disable_numbered: bool,
    /// Runtime flags the flavor accepts (canonical letters).
    pub runtime_flags: &'static str,
    /// Characters that end a line for ^ and $ under m (multiline).
    pub line_breaks: &'static str,
    /// Under m, \r\n counts as one line break: no ^ or $ between \r and \n (Java).
    pub crlf_single_break: bool,
    /// Under m, ^ also matches at the very end of the text after a final line break.
    pub caret_after_final_break: bool,
    /// m also makes . and [^…] stop at \n (POSIX REG_NEWLINE). Without m, . matches
    /// every character, and there is no s flag.
    pub newline_flag_restricts: bool,
    /// The longest of the leftmost matches wins (POSIX), rather than the first
    /// alternative or quantifier choice that succeeds (every backtracking flavor).
    pub leftmost_longest: bool,
    /// \d, [[:digit:]] and [[:xdigit:]] are ASCII even where letters are Unicode.
    pub posix_digit_ascii: bool,
    /// \w includes `_` (everywhere but Emacs, where `_` has symbol syntax).
    pub word_has_underscore: bool,
}

const ASCII_SPACE_WITH_VT: &str = "\t\n\u{B}\u{C}\r ";
const ASCII_SPACE_NO_VT: &str = "\t\n\u{C}\r ";

const BASE: Semantics = Semantics {
    dollar_before_final_newline: true,
    anchors_always_multiline: false,
    unicode_digit: true,
    unicode_word: true,
    space: Space::Unicode,
    dot_excludes: "\n",
    posix_unicode: true,
    unnamed_groups_numbered_first: false,
    named_groups_disable_numbered: false,
    runtime_flags: "imsx",
    line_breaks: "\n",
    crlf_single_break: false,
    caret_after_final_break: false,
    newline_flag_restricts: false,
    leftmost_longest: false,
    posix_digit_ascii: false,
    word_has_underscore: true,
};

/// Semantics for `flavor`, in FLAVORS order. `None` for an unknown flavor.
pub fn semantics(flavor: &str) -> Option<&'static Semantics> {
    const JAVASCRIPT: Semantics = Semantics {
        dollar_before_final_newline: false,
        unicode_digit: false,
        unicode_word: false,
        space: Space::JavaScript,
        dot_excludes: "\n\r\u{2028}\u{2029}",
        posix_unicode: false,
        runtime_flags: "ims",
        line_breaks: "\n\r\u{2028}\u{2029}",
        caret_after_final_break: true,
        ..BASE
    };
    const PCRE2: Semantics = BASE;
    const PERL: Semantics = BASE;
    const PYTHON: Semantics = Semantics { posix_unicode: false, caret_after_final_break: true, ..BASE };
    const DOTNET: Semantics = Semantics {
        posix_unicode: false,
        unnamed_groups_numbered_first: true,
        caret_after_final_break: true,
        ..BASE
    };
    const JAVA: Semantics = Semantics {
        unicode_digit: false,
        unicode_word: false,
        space: Space::Ascii(ASCII_SPACE_WITH_VT),
        dot_excludes: "\n\r\u{85}\u{2028}\u{2029}",
        posix_unicode: false,
        line_breaks: "\n\r\u{85}\u{2028}\u{2029}",
        crlf_single_break: true,
        ..BASE
    };
    const RUBY: Semantics = Semantics {
        anchors_always_multiline: true,
        unicode_digit: false,
        unicode_word: false,
        space: Space::Ascii(ASCII_SPACE_WITH_VT),
        named_groups_disable_numbered: true,
        runtime_flags: "isx",
        ..BASE
    };
    const GO: Semantics = Semantics {
        dollar_before_final_newline: false,
        unicode_digit: false,
        unicode_word: false,
        space: Space::Ascii(ASCII_SPACE_NO_VT),
        posix_unicode: false,
        runtime_flags: "ims",
        caret_after_final_break: true,
        ..BASE
    };
    const RUST: Semantics = Semantics {
        dollar_before_final_newline: false,
        posix_unicode: false,
        caret_after_final_break: true,
        ..BASE
    };
    // POSIX ERE as musl implements it, in a UTF-8 locale.
    const POSIX: Semantics = Semantics {
        dollar_before_final_newline: false,
        unicode_digit: false,
        unicode_word: true,
        space: Space::Posix,
        dot_excludes: "",
        posix_unicode: true,
        runtime_flags: "im",
        caret_after_final_break: true,
        newline_flag_restricts: true,
        leftmost_longest: true,
        posix_digit_ascii: true,
        ..BASE
    };
    // C++ std::regex (ECMAScript grammar) as libstdc++ implements it, matching
    // wide strings in a UTF-8 locale. Lines end only at \n and \r under m,
    // although . excludes U+2028 and U+2029 too.
    const CPP: Semantics = Semantics {
        dollar_before_final_newline: false,
        unicode_digit: false,
        unicode_word: true,
        space: Space::Glibc,
        dot_excludes: "\n\r\u{2028}\u{2029}",
        posix_unicode: true,
        runtime_flags: "im",
        line_breaks: "\n\r",
        caret_after_final_break: true,
        posix_digit_ascii: true,
        ..BASE
    };
    // ICU: Java's line rules (\r\n is one break), with Unicode \d, \w, \s and
    // POSIX classes, and no ^ after a final line break.
    const ICU: Semantics = Semantics {
        dot_excludes: "\n\r\u{85}\u{2028}\u{2029}",
        line_breaks: "\n\r\u{85}\u{2028}\u{2029}",
        crlf_single_break: true,
        ..BASE
    };
    // Emacs, matching strings with the standard syntax table: ^ and $ always
    // match at line breaks, . never matches a newline, \w has no underscore.
    const EMACS: Semantics = Semantics {
        anchors_always_multiline: true,
        unicode_digit: false,
        space: Space::Emacs,
        runtime_flags: "i",
        caret_after_final_break: true,
        posix_digit_ascii: true,
        word_has_underscore: false,
        ..BASE
    };
    const TABLE: [&Semantics; 13] = [&JAVASCRIPT, &PCRE2, &PERL, &PYTHON, &DOTNET, &JAVA, &RUBY, &GO, &RUST, &POSIX, &CPP, &ICU, &EMACS];

    let column = FLAVORS.iter().position(|f| *f == flavor)?;
    TABLE.get(column).copied()
}

/// Every flavor's semantics as `{ flavor: { property: value } }`.
pub fn table_json() -> Value {
    let mut out = Map::new();
    for flavor in FLAVORS {
        let value = semantics(flavor).map_or(Value::Null, |s| json!(s));
        out.insert((*flavor).to_string(), value);
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_flavor_has_semantics() {
        for flavor in FLAVORS {
            assert!(semantics(flavor).is_some(), "{flavor}");
        }
        assert!(semantics("cobol").is_none());
    }

    #[test]
    fn spot_checks_match_the_measurements() {
        assert!(!semantics("go").unwrap().dollar_before_final_newline);
        assert!(semantics("ruby").unwrap().anchors_always_multiline);
        assert!(semantics(".NET").unwrap().unnamed_groups_numbered_first);
        assert_eq!(semantics("java").unwrap().dot_excludes.chars().count(), 5);
        assert_eq!(semantics("go").unwrap().space, Space::Ascii("\t\n\u{C}\r "));
        let posix = semantics("posix").unwrap();
        assert!(posix.leftmost_longest && posix.newline_flag_restricts);
        assert_eq!(posix.dot_excludes, "");
    }
}
