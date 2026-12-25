//! Cross-flavor transpiler, built on the universal parser.
//!
//! The source pattern is parsed into the universal AST, then re-emitted in the
//! target flavor's syntax so that it keeps its *meaning*, using the measured
//! feature table (features.rs) and semantics table (semantics.rs). For each
//! construct there are three outcomes:
//! - an exact translation, recorded in `rewrites` when the text had to change;
//! - a translation that cannot be exact (e.g. `\w` covers Unicode in one flavor
//!   and only ASCII in the other), kept with an explanation in `warnings`;
//! - a refusal (`Err`) when the target has no equivalent at all. URDT never
//!   silently changes what a pattern matches.

use crate::features::{support, Feature, Support};
use crate::semantics::{semantics, Semantics, Space};
use crate::syntax::{self, Node, Token};

/// Flavors the engine knows about.
/// `posix` is POSIX ERE (regcomp with REG_EXTENDED), as musl implements it.
/// `cpp` is C++ std::regex with the ECMAScript grammar, as libstdc++ implements it.
/// `icu` is ICU's regex (MySQL 8, Swift's NSRegularExpression, R's stringi, Android).
/// `emacs` is Emacs Lisp regex, as `string-match` reads it.
pub const FLAVORS: &[&str] = &["javascript", "pcre2", "perl", "python", ".NET", "java", "ruby", "go", "rust", "posix", "cpp", "icu", "emacs"];

pub fn check_flavor(flavor: &str) -> Result<(), String> {
    if FLAVORS.contains(&flavor) {
        Ok(())
    } else {
        Err(format!("unknown flavor '{flavor}'; expected one of {FLAVORS:?}"))
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Translation {
    pub pattern: String,
    /// Runtime flags to run the translated pattern with.
    pub flags: String,
    /// Exact rewrites that changed the text, in plain words.
    pub rewrites: Vec<String>,
    /// Places where the translation cannot match exactly the same text.
    pub warnings: Vec<String>,
    /// For posix, which has no named groups: the source name of each capture
    /// group in the translated pattern, in order (None for unnamed ones), so
    /// results can still report groups by name. Empty for other targets.
    pub group_names: Vec<Option<String>>,
}

/// Translate `pattern`, written for `from`, into `to`. `flags` are the runtime
/// flags (i, m, s, x) that both flavors will be run with.
pub fn translate(pattern: &str, from: &str, to: &str, flags: &str) -> Result<Translation, String> {
    check_flavor(from)?;
    check_flavor(to)?;
    if from == to {
        return Ok(Translation { pattern: pattern.to_string(), flags: flags.to_string(), ..Translation::default() });
    }
    let parsed = syntax::parse_for(pattern, from, flags.contains('x'))
        .map_err(|e| format!("pattern does not parse (at {}): {}", e.index, e.message))?;

    // The source must really support what it uses; otherwise its meaning is unknown.
    // The exceptions are different meanings the emitter knows exactly:
    // - Python's \Z is the very end of the text (everyone else's \z);
    // - outside PCRE2, Perl and Java, \v is the single vertical-tab character;
    // - Ruby's \h is a hex digit.
    let known_meaning = |feature: Feature| {
        (from == "python" && feature == Feature::EndOfTextBeforeNewline)
            || feature == Feature::VerticalSpace
            || (from == "ruby" && feature == Feature::HorizontalSpace)
    };
    for (feature, _) in &parsed.features {
        match support(from, *feature) {
            Some(Support::Supported) => {}
            Some(Support::DifferentMeaning) if known_meaning(*feature) => {}
            Some(Support::DifferentMeaning) => {
                return Err(format!(
                    "{from} reads {} differently, so the pattern's meaning there is not portable",
                    feature.describe()
                ));
            }
            _ => return Err(format!("{} is not valid {from}", feature.describe())),
        }
    }

    if parsed.explicit_numbering {
        return Err("explicitly numbered groups \\(?N:…\\) are not translated".to_string());
    }
    let mut groups = Vec::new();
    collect_groups(&parsed.ast, &mut groups);
    let mut group_starts = Vec::new();
    collect_group_starts(&parsed.ast, &mut group_starts);
    let (Some(src), Some(tgt)) = (semantics(from), semantics(to)) else {
        return Err("unknown flavor".to_string());
    };
    // Runtime flags carry over, except where the target has no such flag and
    // does not need it: Ruby's anchors are always line-based (m), and x-mode
    // whitespace and comments are already gone from the re-emitted pattern.
    let mut out = Translation::default();
    for flag in flags.chars() {
        if tgt.runtime_flags.contains(flag) {
            out.flags.push(flag);
        } else if flag == 'm' && tgt.anchors_always_multiline {
            out.rewrites.push(format!("m flag dropped: {to}'s ^ and $ always match at line breaks"));
        } else if flag == 's' && tgt.newline_flag_restricts {
            // The dot is written out to keep its meaning (see Emitter::dot).
            out.rewrites.push(format!("s flag dropped: {to} has none; its . matches newlines unless m"));
        } else if flag == 's' {
            out.rewrites.push(format!("s flag dropped: {to} has none, so . is written to match line breaks"));
        } else if flag == 'x' {
            out.rewrites.push(format!("x flag dropped: {to} has none, and the translated pattern does not need it"));
        } else {
            return Err(format!("{to} has no '{flag}' flag"));
        }
    }

    let mut emitter = Emitter {
        from,
        to,
        src,
        tgt,
        groups,
        group_starts,
        // `extended` follows the target: literal spaces need escaping only if it runs in x mode.
        mode: Mode { multiline: flags.contains('m'), dotall: flags.contains('s'), extended: out.flags.contains('x') },
        out,
        source_len: pattern.encode_utf16().count(),
    };
    let text = emitter.emit(&parsed.ast)?;
    emitter.out.pattern = text;
    if src.leftmost_longest != tgt.leftmost_longest && choices_can_differ(&parsed.ast) {
        let (longest, first) = if src.leftmost_longest { (from, to) } else { (to, from) };
        emitter.warn(format!(
            "{longest} picks the longest match at each position, {first} the first one that succeeds; \
             with alternation or several quantifiers they can match different text"
        ));
    }
    Ok(emitter.out)
}

/// Whether leftmost-longest (POSIX) and leftmost-first (backtracking) matching
/// can pick different text: only with alternation or more than one variable
/// quantifier. A single greedy quantifier backs off one step at a time, so it
/// already finds the longest match, and a fixed count such as {4} has no choice.
fn choices_can_differ(node: &Node) -> bool {
    fn walk(node: &Node, quantifiers: &mut u32) -> bool {
        match &node.token {
            Token::Alternation(_) => true,
            Token::Quantifier { min, max, inner, .. } => {
                if *max != Some(*min) {
                    *quantifiers += 1;
                }
                *quantifiers > 1 || walk(inner, quantifiers)
            }
            Token::CaptureGroup { inner, .. } | Token::Group { inner, .. } => walk(inner, quantifiers),
            Token::Concat(items) => items.iter().any(|n| walk(n, quantifiers)),
            _ => false,
        }
    }
    walk(node, &mut 0)
}

/// One member of a bracket expression, decoded from its Perl-style text.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Char(char),
    Range(char, char),
    /// A POSIX class name such as "alpha".
    Class(String),
}

/// Decode Perl-escaped class text ("a-z", "\\]", "\\x41", "\\t \u{A0}") into pieces.
fn decode_members(text: &str) -> Result<Vec<Piece>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let hex = |digits: &[char]| -> Result<char, String> {
        let s: String = digits.iter().collect();
        u32::from_str_radix(&s, 16).ok().and_then(char::from_u32).ok_or_else(|| format!("bad escape in {text}"))
    };
    let atom = |i: &mut usize| -> Result<char, String> {
        let c = *chars.get(*i).ok_or_else(|| format!("unexpected end of {text}"))?;
        *i += 1;
        if c != '\\' {
            return Ok(c);
        }
        let k = *chars.get(*i).ok_or_else(|| format!("lone backslash in {text}"))?;
        *i += 1;
        Ok(match k {
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'f' => '\u{C}',
            'e' => '\u{1B}',
            'a' => '\u{7}',
            'b' => '\u{8}',
            'x' | 'u' if chars.get(*i) == Some(&'{') => {
                let end = chars[*i..].iter().position(|&c| c == '}').ok_or_else(|| format!("bad escape in {text}"))?;
                let value = hex(&chars[*i + 1..*i + end])?;
                *i += end + 1;
                value
            }
            'x' | 'u' => {
                let len = if k == 'x' { 2 } else { 4 };
                let digits = chars.get(*i..*i + len).ok_or_else(|| format!("bad escape in {text}"))?;
                *i += len;
                hex(digits)?
            }
            '0' => {
                let mut code = 0;
                for _ in 0..2 {
                    let Some(d) = chars.get(*i).and_then(|c| c.to_digit(8)) else { break };
                    code = code * 8 + d;
                    *i += 1;
                }
                char::from_u32(code).ok_or_else(|| format!("bad escape in {text}"))?
            }
            'c' => {
                let letter = chars.get(*i).filter(|c| c.is_ascii_alphabetic()).ok_or_else(|| format!("bad escape in {text}"))?;
                *i += 1;
                char::from(letter.to_ascii_uppercase() as u8 % 32)
            }
            c if c.is_ascii_alphanumeric() => return Err(format!("\\{c} has no POSIX bracket equivalent")),
            c => c,
        })
    };
    let mut pieces = Vec::new();
    while i < chars.len() {
        if chars[i] == '[' && chars.get(i + 1) == Some(&':') {
            let end = (i + 2..chars.len().saturating_sub(1)).find(|&j| chars[j] == ':' && chars[j + 1] == ']');
            let end = end.ok_or_else(|| format!("bad class in {text}"))?;
            pieces.push(Piece::Class(chars[i + 2..end].iter().collect()));
            i = end + 2;
            continue;
        }
        let from = atom(&mut i)?;
        if chars.get(i) == Some(&'-') && i + 1 < chars.len() {
            i += 1;
            let to = atom(&mut i)?;
            pieces.push(Piece::Range(from, to));
        } else {
            pieces.push(Piece::Char(from));
        }
    }
    Ok(pieces)
}

/// Whether a class member uses an escape that some flavors read differently or
/// not at all: \u, \x{…}, \x80 and above (a raw byte in Ruby), octal, \c,
/// \a, \e and \b. Perl, for one, reads \u as "upper-case the next character".
fn has_unportable_escape(text: &str) -> bool {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            continue;
        }
        match chars.next() {
            Some('u' | '0' | 'c' | 'a' | 'e' | 'b') => return true,
            Some('x') => {
                if chars.clone().next().is_some_and(|d| d == '{' || d.to_digit(16).is_some_and(|v| v >= 8)) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Unicode script names that PCRE2 and Perl accept bare, as in \p{Greek}.
const SCRIPTS: &[&str] = &[
    "Arabic", "Armenian", "Bengali", "Bopomofo", "Braille", "Cherokee", "Coptic", "Cyrillic", "Devanagari",
    "Ethiopic", "Georgian", "Gothic", "Greek", "Gujarati", "Gurmukhi", "Han", "Hangul", "Hebrew", "Hiragana",
    "Kannada", "Katakana", "Khmer", "Lao", "Latin", "Malayalam", "Mongolian", "Myanmar", "Ogham", "Oriya",
    "Runic", "Sinhala", "Syriac", "Tagalog", "Tamil", "Telugu", "Thaana", "Thai", "Tibetan",
];

/// A POSIX bracket expression for `pieces`: `]` first, `-` last, `^` never first,
/// no backslashes (they are literal in POSIX brackets).
fn posix_bracket(pieces: &[Piece], negated: bool) -> Result<String, String> {
    let has = |c: char| pieces.contains(&Piece::Char(c));
    let mut middle = String::new();
    let mut caret = false;
    let mut open = false;
    for piece in pieces {
        match piece {
            Piece::Char(']' | '-') => {}
            Piece::Char('^') => caret = true,
            Piece::Char('[') => open = true,
            Piece::Char(c) => middle.push(*c),
            Piece::Range(a, b) => {
                if [a, b].iter().any(|c| matches!(c, ']' | '-' | '^' | '[')) {
                    return Err(format!("range {a}-{b} cannot be written portably in a POSIX bracket"));
                }
                middle.push_str(&format!("{a}-{b}"));
            }
            Piece::Class(name) => middle.push_str(&format!("[:{name}:]")),
        }
    }
    let close_first = has(']');
    if !negated && pieces.len() == 1 && caret {
        return Ok("\\^".to_string());
    }
    let mut out = String::from("[");
    if negated {
        out.push('^');
    }
    if close_first {
        out.push(']');
    }
    // `^` is literal anywhere but first; `[` last so it never starts "[:".
    let caret_first = caret && !close_first && middle.is_empty() && !negated;
    if caret && !caret_first {
        middle.push('^');
    }
    out.push_str(&middle);
    if caret_first {
        // Only `^` (and maybe `[` or `-`): put another member before it.
        if open {
            out.push('[');
            open = false;
        } else if has('-') {
            return Ok("[-^]".to_string());
        }
        out.push('^');
    }
    if open {
        out.push('[');
    }
    if has('-') {
        out.push('-');
    }
    out.push(']');
    Ok(out)
}

/// How many characters `node` always matches, or None if that can vary.
fn fixed_width(node: &Node) -> Option<u32> {
    match &node.token {
        Token::Empty | Token::Assertion(_) | Token::Comment(_) | Token::InlineFlags(_) | Token::Lookaround { .. } => Some(0),
        Token::Literal(_) | Token::Dot | Token::NegatedClass(_) => Some(1),
        Token::Class(items) => (!items.iter().any(|i| i == "\\R")).then_some(1),
        Token::CaptureGroup { inner, .. } | Token::Group { inner, .. } | Token::AtomicGroup(inner) => fixed_width(inner),
        Token::Concat(items) => items.iter().try_fold(0u32, |sum, i| sum.checked_add(fixed_width(i)?)),
        Token::Alternation(branches) => {
            let first = fixed_width(branches.first()?)?;
            branches.iter().all(|b| fixed_width(b) == Some(first)).then_some(first)
        }
        Token::Quantifier { min, max, inner, .. } if *max == Some(*min) => fixed_width(inner)?.checked_mul(*min),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Mode {
    multiline: bool,
    dotall: bool,
    extended: bool,
}

/// One escape token that can stand outside brackets: \d, \x0B, \p{L}, \P{Nd}.
fn is_single_escape(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('\\') else { return false };
    let mut chars = rest.chars();
    match chars.next() {
        Some('p' | 'P') => {
            let tail: String = chars.collect();
            tail.len() == 1 || (tail.starts_with('{') && tail.ends_with('}') && !tail[1..].contains('{'))
        }
        Some('x') => {
            let tail: String = chars.collect();
            tail.len() == 2 && tail.chars().all(|c| c.is_ascii_hexdigit())
        }
        Some(c) if c.is_ascii_alphabetic() => chars.next().is_none(),
        _ => false,
    }
}

/// Where each capture group opens (UTF-16), for resolving relative references.
fn collect_group_starts(node: &Node, out: &mut Vec<usize>) {
    match &node.token {
        Token::CaptureGroup { inner, .. } => {
            out.push(node.span[0]);
            collect_group_starts(inner, out);
        }
        Token::Quantifier { inner, .. }
        | Token::Group { inner, .. }
        | Token::Lookaround { inner, .. }
        | Token::AtomicGroup(inner) => collect_group_starts(inner, out),
        Token::Conditional { assertion, yes, no, .. } => {
            for n in [assertion.as_deref(), Some(&**yes), no.as_deref()].into_iter().flatten() {
                collect_group_starts(n, out);
            }
        }
        Token::Alternation(items) | Token::Concat(items) => items.iter().for_each(|n| collect_group_starts(n, out)),
        _ => {}
    }
}

/// Capture groups in opening order: (index, name).
fn collect_groups(node: &Node, out: &mut Vec<(u32, Option<String>)>) {
    match &node.token {
        Token::CaptureGroup { index, name, inner } => {
            out.push((*index, name.clone()));
            collect_groups(inner, out);
        }
        Token::Quantifier { inner, .. }
        | Token::Group { inner, .. }
        | Token::Lookaround { inner, .. }
        | Token::AtomicGroup(inner) => collect_groups(inner, out),
        Token::Conditional { assertion, yes, no, .. } => {
            if let Some(assertion) = assertion {
                collect_groups(assertion, out);
            }
            collect_groups(yes, out);
            if let Some(no) = no {
                collect_groups(no, out);
            }
        }
        Token::Alternation(items) | Token::Concat(items) => items.iter().for_each(|n| collect_groups(n, out)),
        _ => {}
    }
}

enum Anchor {
    TextStart,
    LineStart,
    TextEnd,
    TextEndOrFinalNewline,
    LineEnd,
}

/// A `\d`, `\w` or `\s` after translation.
enum Shorthand {
    /// Same text works in the target.
    Keep(String),
    /// Must be spelled out as these class members; `negated` for `\D` and friends.
    Members { members: String, negated: bool },
}

struct Emitter<'a> {
    from: &'a str,
    to: &'a str,
    src: &'static Semantics,
    tgt: &'static Semantics,
    groups: Vec<(u32, Option<String>)>,
    group_starts: Vec<usize>,
    mode: Mode,
    out: Translation,
    /// UTF-16 length of the source pattern.
    source_len: usize,
}

impl Emitter<'_> {
    /// The target is POSIX ERE: no escapes but `\` before a special character,
    /// no (?…) groups, and brackets where a backslash is literal.
    fn target_is_posix(&self) -> bool {
        self.to == "posix"
    }

    fn source_is_posix(&self) -> bool {
        self.from == "posix"
    }

    /// Emacs writes groups, alternation and intervals with a backslash, and
    /// its brackets follow POSIX rules (no escapes inside).
    fn target_is_emacs(&self) -> bool {
        self.to == "emacs"
    }

    /// Brackets where a backslash is literal: posix and emacs.
    fn posix_brackets(&self) -> bool {
        self.target_is_posix() || self.target_is_emacs()
    }

    /// `open` + `body` + the closing parenthesis, spelled for the target.
    fn wrap(&self, open: &str, body: &str) -> String {
        if self.target_is_emacs() {
            let open = match open {
                "(" => "\\(",
                "(?:" => "\\(?:",
                other => other,
            };
            format!("{open}{body}\\)")
        } else {
            format!("{open}{body})")
        }
    }

    /// The target has no named groups (posix, cpp): names are written as plain
    /// groups, and `group_names` records which number each name became.
    fn names_by_number(&self) -> bool {
        !self.supports(Feature::NamedGroupAngle) && !self.supports(Feature::NamedGroupPython)
    }

    /// The number a named group gets in a target without names: its position
    /// among the groups that still capture there.
    fn named_group_number(&self, name: &str) -> Result<u32, String> {
        let drops_plain = self.src.named_groups_disable_numbered && self.has_named_groups();
        let mut number = 0;
        for (_, group) in &self.groups {
            if group.is_some() || !drops_plain {
                number += 1;
            }
            if group.as_deref() == Some(name) {
                return Ok(number);
            }
        }
        Err(format!("\\k<{name}> refers to a group that does not exist"))
    }

    /// The characters `.` does not match, as `sem`'s flavor runs it now.
    fn dot_excludes(&self, sem: &Semantics, runs_with_s: bool) -> &'static str {
        if sem.newline_flag_restricts {
            if self.mode.multiline { "\n" } else { "" }
        } else if runs_with_s {
            ""
        } else {
            sem.dot_excludes
        }
    }

    fn supports(&self, feature: Feature) -> bool {
        support(self.to, feature) == Some(Support::Supported)
    }

    fn unsupported(&self, feature: Feature) -> String {
        format!("{} is not supported by {}", feature.describe(), self.to)
    }

    fn require(&self, feature: Feature) -> Result<(), String> {
        if self.supports(feature) {
            Ok(())
        } else {
            Err(self.unsupported(feature))
        }
    }

    fn rewrite(&mut self, note: String) {
        if !self.out.rewrites.contains(&note) {
            self.out.rewrites.push(note);
        }
    }

    fn warn(&mut self, note: String) {
        if !self.out.warnings.contains(&note) {
            self.out.warnings.push(note);
        }
    }

    fn has_named_groups(&self) -> bool {
        self.groups.iter().any(|(_, name)| name.is_some())
    }

    // ---- group numbers --------------------------------------------------

    /// Group indexes in the order a flavor numbers them.
    fn numbering(&self, sem: &Semantics) -> Vec<u32> {
        if sem.unnamed_groups_numbered_first {
            let unnamed = self.groups.iter().filter(|(_, n)| n.is_none()).map(|(i, _)| *i);
            let named = self.groups.iter().filter(|(_, n)| n.is_some()).map(|(i, _)| *i);
            unnamed.chain(named).collect()
        } else {
            self.groups.iter().map(|(i, _)| *i).collect()
        }
    }

    /// Map a group number as the source means it to the number the target needs.
    fn map_group_number(&mut self, n: u32) -> Result<u32, String> {
        let source_order = self.numbering(self.src);
        let Some(&group) = source_order.get((n as usize).wrapping_sub(1)) else {
            return Err(format!("\\{n} refers to a group that does not exist"));
        };
        if self.tgt.named_groups_disable_numbered && self.has_named_groups() {
            return Err(format!(
                "{} does not allow numbered references in a pattern with named groups",
                self.to
            ));
        }
        let target_order = self.numbering(self.tgt);
        let position = target_order.iter().position(|&g| g == group).unwrap_or(0);
        let mapped = position as u32 + 1;
        if mapped != n {
            self.rewrite(format!(
                "group {n} renumbered to {mapped}: {} numbers groups differently",
                if self.tgt.unnamed_groups_numbered_first { self.to } else { self.from }
            ));
        }
        Ok(mapped)
    }

    // ---- emission -------------------------------------------------------

    fn emit(&mut self, node: &Node) -> Result<String, String> {
        match &node.token {
            Token::Empty => Ok(String::new()),
            Token::Literal(c) => Ok(self.literal(*c)),
            Token::Dot => self.dot(),
            Token::Class(items) => self.class(items, false, node),
            Token::NegatedClass(items) => self.class(items, true, node),
            Token::Assertion(text) => self.assertion(text, node),
            Token::KeepOut => {
                self.require(Feature::KeepOut)?;
                Ok("\\K".to_string())
            }
            Token::Quantifier { min, max, greedy, possessive, inner } => {
                self.quantifier(*min, *max, *greedy, *possessive, inner)
            }
            Token::CaptureGroup { name, inner, .. } => {
                let open = match name {
                    Some(name) => self.named_group_open(name)?,
                    None if self.src.named_groups_disable_numbered && self.has_named_groups() => {
                        self.rewrite(format!(
                            "plain groups made non-capturing: in {} they do not capture when named groups exist",
                            self.from
                        ));
                        "(?:".to_string()
                    }
                    None => "(".to_string(),
                };
                let open = if self.target_is_posix() {
                    if let Some(name) = name {
                        let number = self.out.group_names.len() + 1;
                        self.rewrite(format!("named group '{name}' written as group {number}: posix has no names, and URDT reports it as '{name}'"));
                    } else if open != "(" {
                        self.rewrite("non-capturing group written as a capturing group: posix has no other kind".to_string());
                    }
                    self.out.group_names.push(if open == "(?:" { None } else { name.clone() });
                    "(".to_string()
                } else if self.names_by_number() {
                    if open == "(?:" {
                        open
                    } else {
                        if let Some(name) = name {
                            let number = self.out.group_names.len() + 1;
                            self.rewrite(format!(
                                "named group '{name}' written as group {number}: {} has no names, and URDT reports it as '{name}'",
                                self.to
                            ));
                        }
                        self.out.group_names.push(name.clone());
                        "(".to_string()
                    }
                } else {
                    open
                };
                let body = self.emit(inner)?;
                Ok(self.wrap(&open, &body))
            }
            Token::Group { flags: None, inner } if self.target_is_posix() => {
                self.rewrite("non-capturing group written as a capturing group: posix has no other kind".to_string());
                self.out.group_names.push(None);
                Ok(format!("({})", self.emit(inner)?))
            }
            Token::Group { flags: None, inner } => {
                let body = self.emit(inner)?;
                Ok(self.wrap("(?:", &body))
            }
            Token::FlavorSpecific(text) => Err(format!("{text} is {}-only syntax, with no equivalent in {}", self.from, self.to)),
            Token::Group { flags: Some(flags), inner } => self.scoped_flags(flags, inner),
            Token::Lookaround { ahead, negated, inner } => {
                self.require(if *ahead { Feature::Lookahead } else { Feature::Lookbehind })?;
                let open = match (ahead, negated) {
                    (true, false) => "(?=",
                    (true, true) => "(?!",
                    (false, false) => "(?<=",
                    (false, true) => "(?<!",
                };
                if !*ahead && self.to == "python" && fixed_width(inner).is_none() {
                    return self.python_lookbehind(open, *negated, inner);
                }
                Ok(format!("{open}{})", self.emit(inner)?))
            }
            Token::AtomicGroup(inner) => {
                self.require(Feature::AtomicGroup)?;
                Ok(format!("(?>{})", self.emit(inner)?))
            }
            Token::Backreference { index, name } => self.backreference(*index, name.as_deref(), node),
            Token::Conditional { condition, assertion, yes, no } => self.conditional(condition, assertion.as_deref(), yes, no.as_deref()),
            Token::Recursion(target) => self.recursion(target),
            Token::InlineFlags(flags) => self.inline_flags(flags, node),
            Token::Comment(text) => {
                if self.supports(Feature::CommentGroup) {
                    Ok(format!("(?#{text})"))
                } else {
                    self.rewrite(format!("comment group dropped: {} has none", self.to));
                    Ok(String::new())
                }
            }
            Token::Alternation(branches) => {
                let parts: Result<Vec<_>, _> = branches.iter().map(|b| self.emit(b)).collect();
                Ok(parts?.join(if self.target_is_emacs() { "\\|" } else { "|" }))
            }
            Token::Concat(items) => {
                let mut out = String::new();
                for (i, item) in items.iter().enumerate() {
                    let text = self.emit(item)?;
                    // Keep "\1" followed by a literal digit from reading as "\10".
                    let next_is_digit = matches!(items.get(i + 1).map(|n| &n.token), Some(Token::Literal(c)) if c.is_ascii_digit());
                    let numbered = matches!(item.token, Token::Backreference { index: Some(_), .. });
                    if numbered && next_is_digit {
                        out.push_str(&self.wrap("(?:", &text));
                    } else {
                        out.push_str(&text);
                    }
                }
                Ok(out)
            }
        }
    }

    /// Python's lookbehind must have one width. Alternatives of different fixed
    /// widths become one lookbehind each; anything else is refused.
    fn python_lookbehind(&mut self, open: &str, negated: bool, inner: &Node) -> Result<String, String> {
        let mut body = inner;
        while let Token::Group { flags: None, inner } = &body.token {
            body = inner;
        }
        let branches = match &body.token {
            Token::Alternation(branches) if branches.iter().all(|b| fixed_width(b).is_some()) => branches,
            _ => return Err("python's lookbehind must match a fixed number of characters".to_string()),
        };
        let mut parts = Vec::new();
        for branch in branches {
            parts.push(format!("{open}{})", self.emit(branch)?));
        }
        self.rewrite("lookbehind split by alternative: python needs one width per lookbehind".to_string());
        // "Behind is a or b" is either lookbehind; "neither" is both negated ones.
        Ok(format!("(?:{})", parts.join(if negated { "" } else { "|" })))
    }

    fn literal(&self, c: char) -> String {
        const META: &str = "\\^$.|?*+()[]{}";
        if self.target_is_emacs() {
            // Emacs: only these are special; ( ) | { } are plain characters.
            return if "\\^$.*+?[".contains(c) { format!("\\{c}") } else { c.to_string() };
        }
        if self.target_is_posix() {
            // Only these are special in POSIX ERE; `\` before anything else is
            // undefined, so `]`, `}` and control characters are written as themselves.
            return if "\\^$.|?*+()[{".contains(c) { format!("\\{c}") } else { c.to_string() };
        }
        match c {
            _ if META.contains(c) => format!("\\{c}"),
            '\n' => "\\n".to_string(),
            '\r' => "\\r".to_string(),
            '\t' => "\\t".to_string(),
            ' ' if self.mode.extended => "\\ ".to_string(),
            '#' if self.mode.extended => "\\#".to_string(),
            _ if (c as u32) < 0x20 || c == '\u{7f}' => format!("\\x{:02X}", c as u32),
            _ => c.to_string(),
        }
    }

    /// A character inside brackets, escaped for any flavor.
    fn class_char(c: char) -> String {
        match c {
            '\n' => "\\n".to_string(),
            '\r' => "\\r".to_string(),
            '\t' => "\\t".to_string(),
            '\\' | ']' | '[' | '^' | '-' => format!("\\{c}"),
            _ if (c as u32) < 0x20 => format!("\\x{:02X}", c as u32),
            _ => c.to_string(),
        }
    }

    fn dot(&mut self) -> Result<String, String> {
        let source = self.dot_excludes(self.src, self.mode.dotall);
        let target = self.dot_excludes(self.tgt, self.mode.dotall && self.tgt.runtime_flags.contains('s'));
        if source == target {
            return Ok(".".to_string());
        }
        if source.is_empty() {
            if self.target_is_emacs() {
                self.rewrite(format!(". written as [^z-a] (any character): in {} it matches line breaks too", self.from));
                return Ok("[^z-a]".to_string());
            }
            if self.target_is_posix() {
                return Err("posix's . cannot match a newline under m (REG_NEWLINE), and posix has no other way to say \"any character\"".to_string());
            }
            self.rewrite(format!(". written as [\\s\\S]: in {} it matches every character, line breaks included", self.from));
            return Ok("[\\s\\S]".to_string());
        }
        self.rewrite(format!(
            ". spelled out: it excludes different line breaks in {} and {}",
            self.from, self.to
        ));
        if self.posix_brackets() {
            let pieces: Vec<Piece> = source.chars().map(Piece::Char).collect();
            return posix_bracket(&pieces, true);
        }
        let excluded: String = source.chars().map(Self::class_char).collect();
        Ok(format!("[^{excluded}]"))
    }

    // ---- anchors --------------------------------------------------------

    fn source_multiline(&self) -> bool {
        self.src.anchors_always_multiline || self.mode.multiline
    }

    fn target_multiline(&self) -> bool {
        self.tgt.anchors_always_multiline || self.mode.multiline
    }

    fn assertion(&mut self, text: &str, node: &Node) -> Result<String, String> {
        let emitted = self.assertion_text(text)?;
        if !self.target_is_emacs() {
            return Ok(emitted);
        }
        // Emacs spells the text anchors \` and \', and its ^ and $ are special
        // only where a branch starts or ends, so elsewhere they get a shy group.
        Ok(match emitted.as_str() {
            "\\A" => "\\`".to_string(),
            "\\z" => "\\'".to_string(),
            "^" if node.span[0] != 0 => "\\(?:^\\)".to_string(),
            "$" if node.span[1] != self.source_len => "\\(?:$\\)".to_string(),
            _ => emitted,
        })
    }

    fn assertion_text(&mut self, text: &str) -> Result<String, String> {
        let anchor = match text {
            "^" => if self.source_multiline() { Anchor::LineStart } else { Anchor::TextStart },
            "$" if self.source_multiline() => Anchor::LineEnd,
            "$" if self.src.dollar_before_final_newline => Anchor::TextEndOrFinalNewline,
            "$" => Anchor::TextEnd,
            "\\A" => Anchor::TextStart,
            "\\z" => Anchor::TextEnd,
            // Python's \Z means the very end, like everyone else's \z.
            "\\Z" if self.from == "python" => Anchor::TextEnd,
            "\\Z" => Anchor::TextEndOrFinalNewline,
            "\\G" => {
                self.require(Feature::ContinueAnchor)?;
                return Ok("\\G".to_string());
            }
            "\\<" | "\\>" if self.from == "emacs" && self.target_is_emacs() => return Ok(text.to_string()),
            "\\<" | "\\>" if self.from == "emacs" => {
                let (look, feature) = if text == "\\<" { ("(?=\\w)", Feature::Lookahead) } else { ("(?<=\\w)", Feature::Lookbehind) };
                self.require(feature)?;
                self.warn(format!(
                    "{text} written as \\b{look}: Emacs's word characters exclude _, {}'s include it",
                    self.to
                ));
                return Ok(format!("\\b{look}"));
            }
            "\\<" | "\\>" => {
                return Err(format!("{text} is a GNU/musl word anchor with no portable meaning"));
            }
            "\\b" | "\\B" if self.source_is_posix() => {
                return Err(format!("{text} has no portable meaning in posix (musl reads it differently from GNU)"));
            }
            "\\b" | "\\B" if self.target_is_posix() => {
                return Err(format!("posix ERE has no word boundary {text}"));
            }
            "\\b" | "\\B" if self.src.unicode_word && !self.tgt.unicode_word => {
                // Java can switch its boundary to Unicode for just this spot.
                if self.to == "java" {
                    self.rewrite(format!("{text} written as (?U:{text}): java's own boundary is ASCII"));
                    return Ok(format!("(?U:{text})"));
                }
                self.warn(format!(
                    "{text} follows ASCII word characters in {}, Unicode ones in {}: results differ next to letters such as é",
                    self.to, self.from
                ));
                return Ok(text.to_string());
            }
            other => return Ok(other.to_string()), // \b, \B
        };
        let emitted = self.anchor(&anchor)?;
        let line_anchor = matches!(anchor, Anchor::LineStart | Anchor::LineEnd);
        if line_anchor && !self.same_line_rules(&anchor) && !emitted.contains("(?<") {
            self.warn(format!(
                "{text} under m: {} and {} disagree on what ends a line, and {} has no lookarounds to keep {}'s rules",
                self.from, self.to, self.to, self.from
            ));
        }
        if emitted != text {
            self.rewrite(format!("{text} written as {emitted} for {}", self.to));
        }
        Ok(emitted)
    }

    fn anchor(&self, anchor: &Anchor) -> Result<String, String> {
        let multiline = self.target_multiline();
        let refuse = |what: &str| {
            Err(format!(
                "{} cannot express {what}{}",
                self.to,
                if self.mode.multiline { " under the m flag" } else { "" }
            ))
        };
        match anchor {
            Anchor::TextStart if !multiline => Ok("^".to_string()),
            Anchor::TextStart if self.supports(Feature::StartOfText) => Ok("\\A".to_string()),
            Anchor::TextStart => refuse("a start-of-text anchor"),
            Anchor::LineStart | Anchor::LineEnd if !self.same_line_rules(anchor) => self.emulated_line_anchor(anchor),
            Anchor::LineStart if multiline => Ok("^".to_string()),
            Anchor::LineStart if self.supports(Feature::ScopedFlags) => Ok("(?m:^)".to_string()),
            Anchor::LineStart => refuse("a start-of-line anchor"),
            Anchor::TextEnd if self.supports(Feature::EndOfText) => Ok("\\z".to_string()),
            Anchor::TextEnd if self.to == "python" => Ok("\\Z".to_string()),
            Anchor::TextEnd if !multiline && !self.tgt.dollar_before_final_newline => Ok("$".to_string()),
            Anchor::TextEnd => refuse("an end-of-text anchor"),
            Anchor::TextEndOrFinalNewline if !multiline && self.tgt.dollar_before_final_newline => Ok("$".to_string()),
            Anchor::TextEndOrFinalNewline if self.to != "python" && self.supports(Feature::EndOfTextBeforeNewline) => {
                Ok("\\Z".to_string())
            }
            Anchor::TextEndOrFinalNewline if self.supports(Feature::Lookahead) => {
                Ok(format!("(?=\\n?{})", self.anchor(&Anchor::TextEnd)?))
            }
            Anchor::TextEndOrFinalNewline => refuse("an end anchor that allows a final newline"),
            Anchor::LineEnd if multiline => Ok("$".to_string()),
            Anchor::LineEnd if self.supports(Feature::ScopedFlags) => Ok("(?m:$)".to_string()),
            Anchor::LineEnd => refuse("an end-of-line anchor"),
        }
    }

    /// Do source and target agree on where this line anchor matches under m?
    fn same_line_rules(&self, anchor: &Anchor) -> bool {
        let (s, t) = (self.src, self.tgt);
        let caret_rule = !matches!(anchor, Anchor::LineStart) || s.caret_after_final_break == t.caret_after_final_break;
        s.line_breaks == t.line_breaks && s.crlf_single_break == t.crlf_single_break && caret_rule
    }

    /// The source's exact line anchor, written with lookarounds:
    /// ^ is "start of text, or just after one of the source's line breaks"; $ is
    /// "end of text, or just before one". Without lookarounds, keep the target's
    /// own anchor and say how it differs.
    fn emulated_line_anchor(&self, anchor: &Anchor) -> Result<String, String> {
        let s = self.src;
        let line_start = matches!(anchor, Anchor::LineStart);
        if !(self.supports(Feature::Lookbehind) && self.supports(Feature::Lookahead)) {
            return self.anchor_with_warning(anchor);
        }
        let breaks: String = s.line_breaks.chars().map(Self::class_char).collect();
        // Java counts \r\n as one break, so it never matches between \r and \n.
        let not_inside_crlf = if s.crlf_single_break { "(?!(?<=\\r)\\n)" } else { "" };
        Ok(if line_start {
            let not_at_end = if s.caret_after_final_break { "" } else { "(?=[\\s\\S])" };
            format!("(?:(?<![\\s\\S])|(?<=[{breaks}]){not_at_end}{not_inside_crlf})")
        } else {
            format!("(?:(?![\\s\\S])|(?=[{breaks}]){not_inside_crlf})")
        })
    }

    /// Fallback for targets without lookarounds: the target's own line anchor.
    fn anchor_with_warning(&self, anchor: &Anchor) -> Result<String, String> {
        // Recorded by the caller via `assertion`, which owns `&mut self`.
        let text = if self.target_multiline() {
            if matches!(anchor, Anchor::LineStart) { "^" } else { "$" }
        } else if self.supports(Feature::ScopedFlags) {
            if matches!(anchor, Anchor::LineStart) { "(?m:^)" } else { "(?m:$)" }
        } else {
            return Err(format!("{} cannot express {}'s line anchors", self.to, self.from));
        };
        Ok(text.to_string())
    }

    // ---- quantifiers and groups ------------------------------------------

    fn quantifier(&mut self, min: u32, max: Option<u32>, greedy: bool, possessive: bool, inner: &Node) -> Result<String, String> {
        // The wrapping group opens before any group inside the body.
        let slot = self.out.group_names.len();
        let mut body = self.emit(inner)?;
        // POSIX stacks quantifiers (a+? is (a+)?); elsewhere that would read as lazy.
        if matches!(inner.token, Token::Concat(_) | Token::Alternation(_) | Token::Quantifier { .. }) {
            if self.target_is_posix() {
                self.rewrite("grouped with a capturing group: posix has no other kind".to_string());
                self.out.group_names.insert(slot, None);
                body = format!("({body})");
            } else {
                body = self.wrap("(?:", &body);
            }
        }
        if self.target_is_emacs() && !possessive {
            let count = match (min, max) {
                (0, None) => "*".to_string(),
                (1, None) => "+".to_string(),
                (0, Some(1)) => "?".to_string(),
                (n, Some(m)) if n == m => format!("\\{{{n}\\}}"),
                (n, None) => format!("\\{{{n},\\}}"),
                (n, Some(m)) => format!("\\{{{n},{m}\\}}"),
            };
            if !greedy {
                if count.starts_with('\\') {
                    return Err("emacs has no lazy \\{n,m\\}; only *? +? and ?? are lazy".to_string());
                }
                return Ok(format!("{body}{count}?"));
            }
            return Ok(format!("{body}{count}"));
        }
        if self.target_is_posix() {
            if !greedy {
                return Err("posix has no lazy quantifiers: it always takes the longest match".to_string());
            }
            if min.max(max.unwrap_or(0)) > syntax::POSIX_DUP_MAX {
                return Err(format!("posix allows at most {} repetitions", syntax::POSIX_DUP_MAX));
            }
        }
        let count = match (min, max) {
            (0, None) => "*".to_string(),
            (1, None) => "+".to_string(),
            (0, Some(1)) => "?".to_string(),
            (n, Some(m)) if n == m => format!("{{{n}}}"),
            (n, None) => format!("{{{n},}}"),
            (n, Some(m)) => format!("{{{n},{m}}}"),
        };
        if !possessive {
            return Ok(format!("{body}{count}{}", if greedy { "" } else { "?" }));
        }
        if self.supports(Feature::PossessiveQuantifier) {
            return Ok(format!("{body}{count}+"));
        }
        if self.supports(Feature::AtomicGroup) {
            self.rewrite(format!("possessive quantifier written as an atomic group for {}", self.to));
            return Ok(format!("(?>{body}{count})"));
        }
        Err(self.unsupported(Feature::PossessiveQuantifier))
    }

    fn named_group_open(&self, name: &str) -> Result<String, String> {
        if self.names_by_number() {
            return Ok(format!("(?<{name}>")); // replaced by "(" with a rewrite note
        }
        if self.supports(Feature::NamedGroupAngle) {
            Ok(format!("(?<{name}>"))
        } else if self.supports(Feature::NamedGroupPython) {
            Ok(format!("(?P<{name}>"))
        } else {
            Err(format!("{} has no named groups", self.to))
        }
    }

    fn backreference(&mut self, index: Option<u32>, name: Option<&str>, node: &Node) -> Result<String, String> {
        match (index, name) {
            (Some(n), _) => {
                self.require(Feature::Backreference)?;
                let n = self.map_group_number(n)?;
                if self.target_is_emacs() && n > 9 {
                    return Err(format!("emacs backreferences go up to \\9; \\{n} has no equivalent"));
                }
                Ok(format!("\\{n}"))
            }
            (None, Some(name)) if name.starts_with('-') || name.starts_with('+') => self.relative_backreference(name, node),
            (None, Some(name)) => {
                if self.supports(Feature::NamedBackreference) {
                    Ok(format!("\\k<{name}>"))
                } else if self.supports(Feature::PythonNamedBackreference) {
                    Ok(format!("(?P={name})"))
                } else if self.names_by_number() && self.supports(Feature::Backreference) {
                    let number = self.named_group_number(name)?;
                    self.rewrite(format!("\\k<{name}> written as \\{number}: {} has no named groups", self.to));
                    Ok(format!("\\{number}"))
                } else {
                    Err(self.unsupported(Feature::NamedBackreference))
                }
            }
            (None, None) => Err("empty backreference".to_string()),
        }
    }

    /// `\g{-1}` / `\k<-1>`: kept where the target has a relative form, otherwise
    /// resolved to the absolute group number.
    fn relative_backreference(&mut self, offset: &str, node: &Node) -> Result<String, String> {
        if self.supports(Feature::RelativeBackreference) {
            return Ok(format!("\\g{{{offset}}}"));
        }
        if self.supports(Feature::RubyRelativeBackreference) {
            return Ok(format!("\\k<{offset}>"));
        }
        self.require(Feature::Backreference)?;
        let Ok(delta) = offset.parse::<i64>() else {
            return Err(format!("relative backreference {offset} is not a number"));
        };
        let opened_before = self.group_starts.iter().filter(|&&s| s < node.span[0]).count() as i64;
        let absolute = if delta < 0 { opened_before + delta + 1 } else { opened_before + delta };
        if absolute < 1 || absolute as usize > self.groups.len() {
            return Err(format!("relative backreference {offset} refers to a group that does not exist"));
        }
        let mapped = self.map_group_number(absolute as u32)?;
        self.rewrite(format!("relative backreference {offset} written as \\{mapped} for {}", self.to));
        Ok(format!("\\{mapped}"))
    }

    fn conditional(&mut self, condition: &str, assertion: Option<&Node>, yes: &Node, no: Option<&Node>) -> Result<String, String> {
        self.require(Feature::Conditional)?;
        let condition = if let Ok(n) = condition.parse::<u32>() {
            self.map_group_number(n)?.to_string()
        } else if condition == "assertion" {
            self.require(Feature::AssertionConditional)?;
            let Some(assertion) = assertion else {
                return Err("conditional is missing its assertion".to_string());
            };
            // "(?" + "(?=a)" + yes|no + ")" is the syntax for an assertion condition.
            let test = self.emit(assertion)?;
            let yes = self.emit(yes)?;
            let no = match no {
                Some(no) => format!("|{}", self.emit(no)?),
                None => String::new(),
            };
            return Ok(format!("(?{test}{yes}{no})"));
        } else {
            let name = condition.trim_matches(|c| matches!(c, '<' | '>' | '\''));
            if name.starts_with('R') || name.is_empty() {
                return Err(format!("condition ({condition}) is not translated"));
            }
            if matches!(self.to, "python" | ".NET") { name.to_string() } else { format!("<{name}>") }
        };
        let yes = self.emit(yes)?;
        let no = match no {
            Some(no) => format!("|{}", self.emit(no)?),
            None => String::new(),
        };
        Ok(format!("(?({condition}){yes}{no})"))
    }

    /// Recursion and subroutine calls, in the target's spelling:
    /// (?R) (?1) (?&name) for PCRE2 and Perl, \g<0> \g<1> \g<name> for Ruby.
    fn recursion(&mut self, target: &str) -> Result<String, String> {
        let pcre_style = self.supports(Feature::Recursion);
        if !pcre_style && !self.supports(Feature::OnigurumaSubroutine) {
            return Err(self.unsupported(Feature::Recursion));
        }
        let whole = target == "R" || target == "0";
        let call = if whole {
            if pcre_style { "(?R)".to_string() } else { "\\g<0>".to_string() }
        } else if let Ok(n) = target.parse::<u32>() {
            let n = self.map_group_number(n)?;
            if pcre_style { format!("(?{n})") } else { format!("\\g<{n}>") }
        } else if target.starts_with(['+', '-']) {
            if pcre_style { format!("(?{target})") } else { format!("\\g<{target}>") }
        } else if pcre_style {
            format!("(?&{target})")
        } else {
            format!("\\g<{target}>")
        };
        Ok(call)
    }

    // ---- inline flags ---------------------------------------------------

    /// Canonical (on, off) letters from the source's spelling. Ruby's m means s.
    fn canonical_flags(&self, raw: &str) -> Result<(String, String), String> {
        let (on, off) = raw.split_once('-').unwrap_or((raw, ""));
        let convert = |letters: &str| -> Result<String, String> {
            letters
                .chars()
                .map(|c| match (self.from, c) {
                    ("ruby", 'm') => Ok('s'),
                    (_, 'i' | 'm' | 's' | 'x') => Ok(c),
                    _ => Err(format!("inline flag '{c}' has no portable meaning")),
                })
                .collect()
        };
        Ok((convert(on)?, convert(off)?))
    }

    /// The target's spelling of canonical flags. May be empty.
    fn target_flags(&mut self, on: &str, off: &str, scoped: bool) -> Result<String, String> {
        if self.target_is_posix() {
            return Err("posix has no inline flags; only the runtime flags i and m".to_string());
        }
        if self.to == "javascript" {
            return Err("JavaScript has no inline flags; pass them as runtime flags instead".to_string());
        }
        let needed = if scoped { Feature::ScopedFlags } else { Feature::InlineFlags };
        if !self.supports(needed) {
            return Err(format!("{} has no inline flags; pass them as runtime flags instead", self.to));
        }
        if self.to == "go" && (on.contains('x') || off.contains('x')) {
            return Err("Go has no x (extended) mode".to_string());
        }
        if self.to == "python" && !scoped && !off.is_empty() {
            return Err("Python cannot turn flags off for the whole pattern".to_string());
        }
        let spell = |letters: &str, me: &mut Self| -> String {
            letters
                .chars()
                .filter_map(|c| match (me.to, c) {
                    ("ruby", 's') => Some('m'),
                    ("ruby", 'm') => {
                        me.rewrite("m flag dropped: Ruby's ^ and $ always match at line breaks".to_string());
                        None
                    }
                    _ => Some(c),
                })
                .collect()
        };
        let on = spell(on, self);
        let off = spell(off, self);
        Ok(if off.is_empty() { on } else { format!("{on}-{off}") })
    }

    fn apply_flags(&mut self, on: &str, off: &str) {
        for (letters, value) in [(on, true), (off, false)] {
            for c in letters.chars() {
                match c {
                    'm' => self.mode.multiline = value,
                    's' => self.mode.dotall = value,
                    'x' => self.mode.extended = value,
                    _ => {}
                }
            }
        }
    }

    fn inline_flags(&mut self, raw: &str, node: &Node) -> Result<String, String> {
        let (on, off) = self.canonical_flags(raw)?;
        if self.to == "python" && node.span[0] != 0 {
            return Err("Python allows inline flags only at the start of the pattern; use a scoped group (?i:…)".to_string());
        }
        let spelled = self.target_flags(&on, &off, false)?;
        self.apply_flags(&on, &off);
        Ok(if spelled.is_empty() { String::new() } else { format!("(?{spelled})") })
    }

    fn scoped_flags(&mut self, raw: &str, inner: &Node) -> Result<String, String> {
        let (on, off) = self.canonical_flags(raw)?;
        let spelled = self.target_flags(&on, &off, true)?;
        let saved = self.mode;
        self.apply_flags(&on, &off);
        let body = self.emit(inner);
        self.mode = saved;
        let body = body?;
        Ok(if spelled.is_empty() { format!("(?:{body})") } else { format!("(?{spelled}:{body})") })
    }

    // ---- character classes ----------------------------------------------

    fn class(&mut self, items: &[String], negated: bool, node: &Node) -> Result<String, String> {
        // A shorthand such as \d outside brackets parses as a one-member class.
        let item_width: usize = items.first().map_or(0, |i| i.encode_utf16().count());
        let bare = !negated && items.len() == 1 && node.span[1] - node.span[0] == item_width;
        let negated_shorthand = items.iter().any(|i| matches!(i.as_str(), "\\D" | "\\W" | "\\S"));

        if self.source_is_posix() && self.mode.multiline && (negated || negated_shorthand) {
            if negated && !negated_shorthand {
                // POSIX under m (REG_NEWLINE): [^…] never matches \n. Say so explicitly.
                let mut with_newline = items.to_vec();
                with_newline.push("\\n".to_string());
                self.rewrite("\\n added to [^…]: under m, posix's negated brackets never match a newline".to_string());
                self.mode.multiline = false; // emit once, without re-entering this branch
                let out = self.class(&with_newline, true, node);
                self.mode.multiline = true;
                return out;
            }
            self.warn("under m, posix's \\D, \\W and \\S never match a newline".to_string());
        }
        if self.posix_brackets() {
            if self.target_is_posix() && self.mode.multiline && (negated || negated_shorthand) {
                self.warn("under m, posix's [^…] (and \\D, \\W, \\S) never match a newline".to_string());
            }
            return self.posix_class(items, negated);
        }
        // Emacs's \w has no underscore: [^\W_] elsewhere.
        if self.from == "emacs" && !self.target_is_emacs() {
            let word = |i: &String| i == "\\w" || i == "\\W";
            if items.iter().any(word) {
                if !bare || negated {
                    return Err(format!("Emacs's \\w (no underscore) cannot be written inside a larger class for {}", self.to));
                }
                let upper = items[0] == "\\W";
                self.rewrite(format!("Emacs's {} written as {}: its word characters exclude _", items[0], if upper { "[\\W_]" } else { "[^\\W_]" }));
                if !self.tgt.unicode_word {
                    self.warn(format!("Emacs's \\w covers Unicode letters and digits; {}'s \\w is ASCII", self.to));
                }
                return Ok(if upper { "[\\W_]" } else { "[^\\W_]" }.to_string());
            }
        }

        if bare && items.first().is_some_and(|i| i == "\\R") {
            return self.linebreak();
        }
        // A shorthand together with its own negation, such as [\s\S], is every
        // character in every flavor, whatever the shorthand covers there.
        let has = |x: &str| items.iter().any(|i| i == x);
        if let Some(pair) = ["sS", "dD", "wW"].iter().find(|p| has(&format!("\\{}", &p[..1])) && has(&format!("\\{}", &p[1..]))) {
            return Ok(format!("[{}\\{}\\{}]", if negated { "^" } else { "" }, &pair[..1], &pair[1..]));
        }
        // JavaScript (without the u flag) and .NET match UTF-16 units, so a class
        // cannot hold a character above U+FFFF, which takes two of them.
        let utf16 = |flavor: &str| matches!(flavor, "javascript" | ".NET");
        if utf16(self.to) && !utf16(self.from) {
            let astral = |c: &char| u32::from(*c) > 0xFFFF;
            let holds = |item: &String| {
                item.chars().any(|c| astral(&c))
                    || has_unportable_escape(item)
                        && decode_members(item).is_ok_and(|pieces| pieces.iter().any(|p| match p {
                            Piece::Char(c) => astral(c),
                            Piece::Range(a, b) => astral(a) || astral(b),
                            Piece::Class(_) => false,
                        }))
            };
            if items.iter().any(holds) {
                return Err(format!("{}'s [...] cannot hold characters above U+FFFF", self.to));
            }
        }
        let mut parts = Vec::new();
        let mut negated_members = None;
        for item in items {
            if let Some(kind) = item.strip_prefix('\\').and_then(|r| r.chars().next()).filter(|_| item.chars().count() == 2) {
                if "dDwWsShHvV".contains(kind) {
                    let translated = if "hHvV".contains(kind) { self.space_shorthand(kind)? } else { self.shorthand(kind)? };
                    match translated {
                        Shorthand::Keep(text) => parts.push(text),
                        Shorthand::Members { members, negated: false } => parts.push(members),
                        Shorthand::Members { members, negated: true } => {
                            if items.len() != 1 {
                                return Err(format!("\\{kind} cannot be spelled out inside a larger class for {}", self.to));
                            }
                            negated_members = Some(members);
                        }
                    }
                    continue;
                }
            }
            if item.starts_with("\\p") || item.starts_with("\\P") {
                parts.push(self.property(item)?);
            } else if item.starts_with("[:") {
                parts.push(self.posix(item)?);
            } else if item == "]" || item == "[" {
                parts.push(format!("\\{item}"));
            } else if has_unportable_escape(item) {
                for piece in decode_members(item)? {
                    parts.push(match piece {
                        Piece::Char(c) => Self::class_char(c),
                        Piece::Range(a, b) => format!("{}-{}", Self::class_char(a), Self::class_char(b)),
                        Piece::Class(name) => format!("[:{name}:]"),
                    });
                }
                self.rewrite(format!("{item} written as the characters themselves: {} may not read that escape", self.to));
            } else {
                parts.push(item.clone());
            }
        }

        if let Some(members) = negated_members {
            // [^\D] is \d: two negations cancel.
            return Ok(format!("[{}{members}]", if negated { "" } else { "^" }));
        }
        let joined = parts.concat();
        if bare && is_single_escape(&joined) {
            return Ok(joined); // still a lone shorthand, property or character escape
        }
        Ok(format!("[{}{joined}]", if negated { "^" } else { "" }))
    }

    /// A bracket expression in portable POSIX ERE.
    fn posix_class(&mut self, items: &[String], negated: bool) -> Result<String, String> {
        let mut pieces = Vec::new();
        let mut negate = negated;
        for item in items {
            match item.as_str() {
                "\\d" | "\\D" | "\\w" | "\\W" | "\\s" | "\\S" => {
                    let kind = item.chars().nth(1).unwrap_or('d');
                    if kind.is_ascii_uppercase() {
                        if items.len() != 1 {
                            return Err(format!("{item} cannot be written inside a larger posix bracket"));
                        }
                        negate = !negate;
                    }
                    pieces.extend(self.posix_shorthand(kind.to_ascii_lowercase())?);
                }
                _ if item.starts_with("[:") => {
                    let name = item.trim_start_matches("[:").trim_end_matches(":]").to_string();
                    pieces.extend(self.posix_named_class(&name)?);
                }
                _ if item.starts_with("\\p") || item.starts_with("\\P") => return Err(self.unsupported(Feature::UnicodeProperty)),
                _ if matches!(item.as_str(), "\\h" | "\\H" | "\\v" | "\\V" | "\\R") => {
                    return Err(format!("{item} is not translated to posix"));
                }
                _ => pieces.extend(decode_members(item)?),
            }
        }
        let has_nul = |p: &Piece| matches!(p, Piece::Char('\0') | Piece::Range('\0', _));
        if self.target_is_posix() && pieces.iter().any(has_nul) {
            return Err("posix patterns cannot contain the NUL character".to_string());
        }
        if !negate && pieces.len() == 1 {
            match &pieces[0] {
                Piece::Char(c) => return Ok(self.literal(*c)),
                Piece::Class(name) => return Ok(format!("[[:{name}:]]")),
                Piece::Range(..) => {}
            }
        }
        posix_bracket(&pieces, negate)
    }

    /// \d \w \s as POSIX bracket members, keeping the source's meaning.
    fn posix_shorthand(&mut self, kind: char) -> Result<Vec<Piece>, String> {
        let ascii_word = || vec![Piece::Range('A', 'Z'), Piece::Range('a', 'z'), Piece::Range('0', '9'), Piece::Char('_')];
        Ok(match kind {
            'd' => {
                if self.src.unicode_digit {
                    self.warn(format!("\\d matches Unicode digits in {} but [[:digit:]] only 0-9 in {}", self.from, self.to));
                }
                self.rewrite(format!("\\d written as [[:digit:]] for {}", self.to));
                vec![Piece::Class("digit".to_string())]
            }
            'w' if self.src.unicode_word && !self.src.word_has_underscore => vec![Piece::Class("alnum".to_string())],
            'w' if self.src.unicode_word => {
                self.rewrite(format!("\\w written as [[:alnum:]_] for {}", self.to));
                vec![Piece::Class("alnum".to_string()), Piece::Char('_')]
            }
            'w' => {
                self.rewrite(format!("\\w spelled out as ASCII, as in {}", self.from));
                ascii_word()
            }
            _ => match self.src.space {
                Space::Ascii(members) => {
                    self.rewrite(format!("\\s spelled out as ASCII whitespace, as in {}", self.from));
                    members.chars().map(Piece::Char).collect()
                }
                _ => {
                    self.warn(format!("\\s matches different whitespace in {} and {}'s [[:space:]]", self.from, self.to));
                    vec![Piece::Class("space".to_string())]
                }
            },
        })
    }

    /// A [:name:] class written for posix, keeping the source's meaning.
    fn posix_named_class(&mut self, name: &str) -> Result<Vec<Piece>, String> {
        if name.starts_with('^') {
            return Err(format!("negated POSIX class [:{name}:] is not portable"));
        }
        let digits = matches!(name, "digit" | "xdigit");
        let source_unicode = self.src.posix_unicode && !(digits && self.src.posix_digit_ascii);
        if name == "space" && self.src.space != self.tgt.space {
            if !source_unicode {
                // POSIX's [:space:] in the C locale: the six ASCII whitespace characters.
                self.rewrite(format!("[:space:] spelled out as ASCII whitespace, as in {}", self.from));
                return Ok("\t\n\u{B}\u{C}\r ".chars().map(Piece::Char).collect());
            }
            // Unicode [:space:] sets differ between engines (and need not match the
            // flavor's \s: Ruby's \s is ASCII, its [:space:] is not).
            self.warn(format!("[:space:] matches different whitespace in {} and posix", self.from));
        }
        if source_unicode || digits || name == "space" || name == "punct" || name == "cntrl" || name == "blank" {
            if source_unicode && digits {
                self.warn(format!("[:{name}:] covers Unicode digits in {} but only ASCII in posix", self.from));
            }
            return Ok(vec![Piece::Class(name.to_string())]);
        }
        self.rewrite(format!("[:{name}:] spelled out as ASCII, as in {}", self.from));
        Ok(match name {
            "alpha" => vec![Piece::Range('a', 'z'), Piece::Range('A', 'Z')],
            "alnum" => vec![Piece::Range('a', 'z'), Piece::Range('A', 'Z'), Piece::Range('0', '9')],
            "upper" => vec![Piece::Range('A', 'Z')],
            "lower" => vec![Piece::Range('a', 'z')],
            _ => return Err(format!("POSIX class [:{name}:] is not translated")),
        })
    }

    /// \h and \v, by what they mean in the source.
    fn space_shorthand(&mut self, kind: char) -> Result<Shorthand, String> {
        const HSPACE: &str = "\\t \u{A0}\u{1680}\u{180E}\u{2000}-\u{200A}\u{202F}\u{205F}\u{3000}";
        const VSPACE: &str = "\\n\\x0B\\f\\r\u{85}\u{2028}\u{2029}";
        let negated = kind.is_ascii_uppercase();
        let keep = Shorthand::Keep(format!("\\{kind}"));
        let source_means_space = |f: Feature| support(self.from, f) == Some(Support::Supported);
        match kind.to_ascii_lowercase() {
            'h' if self.from == "ruby" => {
                if self.to == "ruby" {
                    return Ok(keep);
                }
                self.rewrite(format!("Ruby's \\{kind} (a hex digit) spelled out for {}", self.to));
                Ok(Shorthand::Members { members: "0-9A-Fa-f".to_string(), negated })
            }
            'h' if source_means_space(Feature::HorizontalSpace) => {
                if self.supports(Feature::HorizontalSpace) {
                    return Ok(keep);
                }
                self.rewrite(format!("\\{kind} spelled out as horizontal whitespace for {}", self.to));
                Ok(Shorthand::Members { members: HSPACE.to_string(), negated })
            }
            'v' if source_means_space(Feature::VerticalSpace) => {
                if self.supports(Feature::VerticalSpace) {
                    return Ok(keep);
                }
                self.rewrite(format!("\\{kind} spelled out as vertical whitespace for {}", self.to));
                Ok(Shorthand::Members { members: VSPACE.to_string(), negated })
            }
            'v' if !negated => {
                // Here \v is the vertical-tab character. Targets that read \v the
                // same way keep it; the others get \x0B, which means that everywhere.
                if !self.supports(Feature::VerticalSpace) {
                    return Ok(keep);
                }
                self.rewrite(format!("{}'s \\v (vertical tab) written as \\x0B for {}", self.from, self.to));
                Ok(Shorthand::Keep("\\x0B".to_string()))
            }
            _ => Err(format!("\\{kind} has no portable meaning in {}", self.from)),
        }
    }

    /// \R: any line break, with \r\n as one (atomic in PCRE2, Perl, Java, Ruby).
    fn linebreak(&mut self) -> Result<String, String> {
        if self.supports(Feature::Linebreak) {
            return Ok("\\R".to_string());
        }
        let breaks = "\\n\\x0B\\f\\r\u{85}\u{2028}\u{2029}";
        if self.supports(Feature::AtomicGroup) {
            self.rewrite(format!("\\R spelled out as an atomic group for {}", self.to));
            return Ok(format!("(?>\\r\\n|[{breaks}])"));
        }
        self.warn(format!(
            "\\R spelled out for {}, which has no atomic groups: it can backtrack into \\r\\n where \\R would not",
            self.to
        ));
        Ok(format!("(?:\\r\\n|[{breaks}])"))
    }

    fn shorthand(&mut self, kind: char) -> Result<Shorthand, String> {
        let negated = kind.is_ascii_uppercase();
        let lower = kind.to_ascii_lowercase();
        let keep = Shorthand::Keep(format!("\\{kind}"));
        let spell = |members: String| Shorthand::Members { members, negated };
        let ascii_space = |s: &str| -> String { s.chars().map(Self::class_char).collect() };

        let (src_unicode, tgt_unicode) = match lower {
            'd' => (self.src.unicode_digit, self.tgt.unicode_digit),
            'w' => (self.src.unicode_word, self.tgt.unicode_word),
            _ => match (self.src.space, self.tgt.space) {
                (a, b) if a == b => return Ok(keep),
                (Space::Ascii(members), _) => {
                    self.rewrite(format!("\\{kind} spelled out as ASCII whitespace, as in {}", self.from));
                    return Ok(spell(ascii_space(members)));
                }
                _ => {
                    self.warn(format!(
                        "\\{kind} matches different whitespace in {} and {}; no exact translation",
                        self.from, self.to
                    ));
                    return Ok(keep);
                }
            },
        };
        if src_unicode == tgt_unicode {
            return Ok(keep);
        }
        if !src_unicode {
            self.rewrite(format!("\\{kind} spelled out as ASCII, as in {}", self.from));
            return Ok(spell(if lower == 'd' { "0-9".to_string() } else { "A-Za-z0-9_".to_string() }));
        }
        if lower == 'd' && self.supports(Feature::UnicodeProperty) {
            self.rewrite(format!("\\{kind} written as \\{}{{Nd}} to keep Unicode digits", if negated { 'P' } else { 'p' }));
            return Ok(Shorthand::Keep(format!("\\{}{{Nd}}", if negated { 'P' } else { 'p' })));
        }
        self.warn(format!(
            "\\{kind} matches Unicode characters in {} but only ASCII in {}",
            self.from, self.to
        ));
        Ok(keep)
    }

    fn property(&mut self, item: &str) -> Result<String, String> {
        self.require(Feature::UnicodeProperty)?;
        let name = item.get(2..).unwrap_or("").trim_matches(|c| c == '{' || c == '}');
        let mut chars = name.chars();
        let general_category = matches!(chars.next(), Some('L' | 'M' | 'N' | 'P' | 'S' | 'Z' | 'C'))
            && chars.clone().count() <= 1
            && chars.all(|c| c.is_ascii_lowercase());
        if general_category {
            return Ok(item.to_string());
        }
        // Java writes a script as IsGreek. (.NET's IsGreek is a block, not a script.)
        let script = match name.strip_prefix("Is") {
            Some(rest) if self.from == "java" => rest,
            _ => name,
        };
        if SCRIPTS.contains(&script) {
            let kind = item.get(..2).unwrap_or("\\p");
            if self.to == ".NET" {
                return Err(format!(".NET has no Unicode script properties such as {script}, only blocks"));
            }
            if self.to == "java" {
                self.warn(format!("java's Is{script} is the {script} script alone; some engines also count characters shared with it"));
                return Ok(format!("{kind}{{Is{script}}}"));
            }
            if script != name {
                return Ok(format!("{kind}{{{script}}}"));
            }
        }
        self.warn(format!("Unicode property name '{name}' may be spelled differently in {}", self.to));
        Ok(item.to_string())
    }

    fn posix(&mut self, item: &str) -> Result<String, String> {
        let name = item.trim_start_matches("[:").trim_end_matches(":]");
        let digits = matches!(name, "digit" | "xdigit");
        let covers_unicode = |s: &Semantics| s.posix_unicode && !(digits && s.posix_digit_ascii);
        let same_meaning = self.supports(Feature::PosixClass) && covers_unicode(self.src) == covers_unicode(self.tgt);
        // [:space:] is each flavor's own whitespace set, like \s.
        if name == "space" && covers_unicode(self.src) && self.src.space != self.tgt.space {
            self.warn(format!("[:space:] matches different whitespace in {} and {}; no exact translation", self.from, self.to));
            if self.supports(Feature::PosixClass) {
                return Ok(item.to_string());
            }
        } else if same_meaning {
            return Ok(item.to_string());
        }
        if name.starts_with('^') {
            return Err(format!("negated POSIX class {item} is not translated for {}", self.to));
        }
        let (ascii, unicode) = match name {
            "alpha" => ("a-zA-Z", Some("\\p{L}")),
            "digit" => ("0-9", Some("\\p{Nd}")),
            "alnum" => ("a-zA-Z0-9", Some("\\p{L}\\p{Nd}")),
            "upper" => ("A-Z", Some("\\p{Lu}")),
            "lower" => ("a-z", Some("\\p{Ll}")),
            "xdigit" => ("0-9A-Fa-f", Some("0-9A-Fa-f")),
            "space" => ("\\t\\n\\x0B\\f\\r ", None),
            _ => return Err(format!("POSIX class {item} is not translated")),
        };
        if !covers_unicode(self.src) {
            self.rewrite(format!("{item} spelled out as ASCII for {}", self.to));
            return Ok(ascii.to_string());
        }
        if let Some(property) = unicode {
            if self.supports(Feature::UnicodeProperty) {
                self.rewrite(format!("{item} written as {property} to keep Unicode letters and digits"));
                return Ok(property.to_string());
            }
        }
        self.warn(format!("{item} covers Unicode in {} but only ASCII as translated for {}", self.from, self.to));
        Ok(ascii.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(p: &str, from: &str, to: &str) -> String {
        translate(p, from, to, "").map(|t| t.pattern).unwrap_or_else(|e| panic!("{p} {from}->{to}: {e}"))
    }

    fn tr(p: &str, from: &str, to: &str, flags: &str) -> Translation {
        translate(p, from, to, flags).unwrap_or_else(|e| panic!("{p} {from}->{to}: {e}"))
    }

    #[test]
    fn posix_output_is_portable_ere() {
        // Groups: only capturing ones, names dropped with a warning.
        assert_eq!(t("(?:ab)+c", "pcre2", "posix"), "(ab)+c");
        let named = tr("(?<y>\\d{4})-(?:ab)+(?<m>x)", "pcre2", "posix", "");
        assert_eq!(named.pattern, "([[:digit:]]{4})-(ab)+(x)");
        assert_eq!(named.group_names, [Some("y".to_string()), None, Some("m".to_string())]);
        assert_eq!(tr("(?:a|b)+", "pcre2", "posix", "").group_names, [None]);
        assert_eq!(tr("((a)b)+", "pcre2", "posix", "").group_names, [None, None]);
        // Shorthands become classes; brackets put ] first and - last, with no backslashes.
        assert_eq!(t("\\w+", "pcre2", "posix"), "[[:alnum:]_]+");
        assert_eq!(t("\\w+", "javascript", "posix"), "[A-Za-z0-9_]+");
        assert_eq!(t("[\\]a\\-\\\\]", "pcre2", "posix"), "[]a\\-]");
        assert_eq!(t("[\\^]", "pcre2", "posix"), "\\^");
        assert_eq!(t("[^\\d]", "javascript", "posix"), "[^[:digit:]]");
        assert_eq!(t("\\D", "javascript", "posix"), "[^[:digit:]]");
        // Control characters are written as themselves; ] and } need no escape.
        assert_eq!(t("a\\tb\\]\\}", "pcre2", "posix"), "a\tb]}");
        // Things POSIX ERE does not have are refused.
        for p in ["a+?", "(?=a)", "\\bword", "(?i)a", "a++", "(a)\\1", "\\p{L}"] {
            assert!(translate(p, "pcre2", "posix", "").is_err(), "{p}");
        }
    }

    #[test]
    fn posix_dot_and_newline_rules() {
        // POSIX's . matches \n unless m; the source's dot keeps its meaning.
        assert_eq!(t("a.b", "pcre2", "posix"), "a[^\n]b");
        assert_eq!(tr("a.b", "pcre2", "posix", "m").pattern, "a.b");
        assert_eq!(tr("a.b", "pcre2", "posix", "s").pattern, "a.b");
        assert!(translate("a.b", "pcre2", "posix", "ms").is_err());
        assert_eq!(t("a.b", "posix", "pcre2"), "a[\\s\\S]b");
        assert_eq!(tr("a.b", "posix", "pcre2", "m").pattern, "a.b");
        assert_eq!(tr("a.b", "posix", "javascript", "m").pattern, "a[^\\n]b");
        // Under m, POSIX's [^…] never matches \n; other flavors are told so.
        assert_eq!(tr("[^a]", "posix", "pcre2", "m").pattern, "[^a\\n]");
        assert_eq!(t("[^a]", "posix", "pcre2"), "[^a]");
    }

    #[test]
    fn posix_source_reads_posix_syntax() {
        assert_eq!(t("[\\d]+", "posix", "pcre2"), "[\\\\d]+");
        assert_eq!(t("[]a]", "posix", "javascript"), "[\\]a]");
        // musl's [[:digit:]] is ASCII even though its [[:alpha:]] is Unicode.
        assert_eq!(t("[[:digit:]]", "posix", "java"), "[0-9]");
        assert_eq!(t("[[:alpha:]]", "posix", "java"), "[\\p{L}]");
        // a+? is (a+)? in POSIX, not a lazy quantifier.
        assert_eq!(t("a+?", "posix", "pcre2"), "(?:a+)?");
        assert!(translate("\\bx", "posix", "pcre2", "").is_err());
        assert!(translate("(a)\\1", "posix", "pcre2", "").is_err());
        // [:space:] is each flavor's own whitespace set: musl's is not PCRE2's.
        assert!(tr("[[:space:]]", "posix", "pcre2", "").warnings.iter().any(|w| w.contains("whitespace")));
        assert_eq!(t("[[:space:]]", "go", "posix"), "[\t\n\u{B}\u{C}\r ]");
    }

    #[test]
    fn leftmost_longest_differences_are_warned() {
        let out = tr("a|ab", "posix", "pcre2", "");
        assert!(out.warnings.iter().any(|w| w.contains("longest")));
        assert!(tr("x*(xy)?", "pcre2", "posix", "").warnings.iter().any(|w| w.contains("longest")));
        // One greedy quantifier already finds the longest match.
        assert!(tr("ab*c", "pcre2", "posix", "").warnings.is_empty());
        assert!(tr("(?<y>\\d{4})-\\d{2}x+", "javascript", "posix", "").warnings.iter().all(|w| !w.contains("longest")));
    }

    #[test]
    fn cpp_keeps_names_by_number_and_writes_out_what_it_lacks() {
        // No named groups: plain groups, recorded by name; \k<name> becomes \N.
        let out = tr("(?<w>ab)(?:x)(c)\\k<w>", "pcre2", "cpp", "");
        assert_eq!(out.pattern, "(ab)(?:x)(c)\\1");
        assert_eq!(out.group_names, [Some("w".to_string()), None]);
        assert_eq!(t("(?P<w>ab)(?P=w)", "python", "cpp"), "(ab)\\1");
        // No s flag: the dot is written to match line breaks.
        let dotall = tr("a.b", "pcre2", "cpp", "s");
        assert_eq!((dotall.pattern.as_str(), dotall.flags.as_str()), ("a[\\s\\S]b", ""));
        // No inline flags, lookbehind or possessive quantifiers.
        for p in ["(?i)a", "a(?i:b)", "(?<=a)b", "a++"] {
            assert!(translate(p, "pcre2", "cpp", "").is_err(), "{p}");
        }
        // Other targets report no group names.
        assert!(tr("(?<w>a)", "pcre2", "java", "").group_names.is_empty());
    }

    #[test]
    fn emacs_output_uses_emacs_syntax() {
        let out = tr("(?<y>\\d{4})-(?:a|b){2,3}(x)\\k<y>", "pcre2", "emacs", "");
        assert_eq!(out.pattern, "\\([[:digit:]]\\{4\\}\\)-\\(?:a\\|b\\)\\{2,3\\}\\(x\\)\\1");
        assert_eq!(out.group_names, [Some("y".to_string()), None]);
        // ( ) | { } are plain characters in Emacs; . * + ? [ ^ $ \ are escaped.
        assert_eq!(t("\\(a\\|\\{\\.", "pcre2", "emacs"), "(a|{\\.");
        // Text anchors are \` and \'; ^ and $ in mid-pattern get a shy group.
        assert_eq!(t("\\Aa\\z", "pcre2", "emacs"), "\\`a\\'");
        assert_eq!(tr("a|^b$", "pcre2", "emacs", "m").pattern, "a\\|\\(?:^\\)b$");
        // . keeps its meaning: Emacs's . excludes only \n, and [^z-a] is any character.
        assert_eq!(t("a.b", "javascript", "emacs"), "a[^\n\r\u{2028}\u{2029}]b");
        assert_eq!(tr("a.b", "pcre2", "emacs", "s").pattern, "a[^z-a]b");
        for p in ["(?=a)", "(?i)a", "a{2}?", "a++", "\\p{L}"] {
            assert!(translate(p, "pcre2", "emacs", "").is_err(), "{p}");
        }
    }

    #[test]
    fn emacs_source_reads_emacs_syntax() {
        assert_eq!(t("\\(a\\|b\\)+(x)", "emacs", "pcre2"), "(a|b)+\\(x\\)");
        // \` is the start of the text, which Python's ^ already is without m.
        assert_eq!(t("\\`a\\'", "emacs", "python"), "^a\\Z");
        // ^ is always line-based in Emacs, and also matches after a final newline.
        assert_eq!(t("^b", "emacs", "pcre2"), "(?:(?<![\\s\\S])|(?<=[\\n]))b");
        assert_eq!(t("^b", "emacs", "python"), "(?m:^)b");
        // Emacs's \w has no underscore.
        assert_eq!(t("\\w+", "emacs", "pcre2"), "[^\\W_]+");
        assert_eq!(t("\\<a", "emacs", "pcre2"), "\\b(?=\\w)a");
        for p in ["\\s_", "\\=a", "\\_<a", "\\(?2:a\\)"] {
            assert!(translate(p, "emacs", "pcre2", "").is_err(), "{p}");
        }
    }

    #[test]
    fn named_groups_and_backreferences_follow_the_target() {
        assert_eq!(t("(?P<y>a)(?P=y)", "python", "javascript"), "(?<y>a)\\k<y>");
        assert_eq!(t("(?<y>a)\\k<y>", "javascript", "python"), "(?P<y>a)(?P=y)");
        assert_eq!(t("(?'y'a)\\k'y'", "pcre2", "javascript"), "(?<y>a)\\k<y>");
    }

    #[test]
    fn same_meaning_text_is_left_alone() {
        assert_eq!(t("(?<=a)b", "javascript", "python"), "(?<=a)b");
        assert_eq!(t("[(?P<x>)]", "python", "javascript"), "[(?P<x>)]");
        assert_eq!(t("a+?b{2,3}", "pcre2", "java"), "a+?b{2,3}");
    }

    #[test]
    fn possessive_becomes_atomic_where_only_atomic_exists() {
        let out = tr("a++b", "pcre2", ".NET", "");
        assert_eq!(out.pattern, "(?>a+)b");
        assert!(out.rewrites[0].contains("atomic"));
        assert!(translate("a++", "pcre2", "javascript", "").is_err());
    }

    #[test]
    fn anchors_keep_their_meaning() {
        assert_eq!(t("\\Aa", "pcre2", "javascript"), "^a");
        assert!(translate("\\Aa", "pcre2", "javascript", "m").is_err());
        assert_eq!(t("a\\z", "pcre2", "python"), "a\\Z");
        // Python's $ already means "end, or before a final newline", like pcre2's \Z.
        assert_eq!(t("a\\Z", "pcre2", "python"), "a$");
        assert_eq!(t("a\\Z", "pcre2", "javascript"), "a(?=\\n?$)");
        assert_eq!(t("a\\Z", "python", "pcre2"), "a\\z"); // Python's \Z is the very end
    }

    #[test]
    fn dollar_moves_between_final_newline_and_true_end() {
        // pcre2's $ allows a final newline; Go's does not, and Go has no lookahead.
        assert!(translate("a$", "pcre2", "go", "").is_err());
        assert_eq!(t("a$", "go", "pcre2"), "a\\z");
        assert_eq!(t("a$", "pcre2", "javascript"), "a(?=\\n?$)");
    }

    #[test]
    fn ruby_anchors_are_line_based() {
        assert_eq!(t("^b", "ruby", "pcre2"), "(?m:^)b");
        assert_eq!(t("^b", "pcre2", "ruby"), "\\Ab");
    }

    #[test]
    fn ruby_flag_letters_are_translated() {
        assert_eq!(t("(?s)a.b", "pcre2", "ruby"), "(?m)a.b");
        assert_eq!(t("(?m)a.b", "ruby", "pcre2"), "(?s)a.b");
        assert!(translate("(?i)a", "pcre2", "javascript", "").is_err());
    }

    #[test]
    fn python_needs_global_flags_first() {
        assert_eq!(t("(?i)ab", "pcre2", "python"), "(?i)ab");
        assert!(translate("a(?i)b", "pcre2", "python", "").is_err());
        assert_eq!(t("a(?i:b)", "pcre2", "python"), "a(?i:b)");
    }

    #[test]
    fn dot_keeps_its_line_break_rules() {
        assert_eq!(t("a.b", "python", "javascript"), "a[^\\n]b");
        assert_eq!(t("a.b", "pcre2", "perl"), "a.b");
        assert_eq!(tr("a.b", "python", "javascript", "s").pattern, "a.b");
    }

    #[test]
    fn shorthands_keep_ascii_or_unicode_meaning() {
        assert_eq!(t("\\d+", "javascript", "python"), "[0-9]+");
        assert_eq!(t("[\\da-f]", "javascript", "python"), "[0-9a-f]");
        assert_eq!(t("\\D", "javascript", "python"), "[^0-9]");
        assert_eq!(t("\\d", "python", "java"), "\\p{Nd}");
        let js = tr("\\w", "python", "javascript", "");
        assert_eq!(js.pattern, "\\w");
        assert!(!js.warnings.is_empty());
        assert_eq!(t("\\d", "pcre2", "perl"), "\\d");
    }

    #[test]
    fn posix_classes_are_spelled_out_where_needed() {
        assert_eq!(t("[[:alpha:]]", "go", "javascript"), "[a-zA-Z]");
        assert_eq!(t("[[:alpha:]]", "pcre2", "java"), "[\\p{L}]");
        assert_eq!(t("[[:alpha:]]", "pcre2", "perl"), "[[:alpha:]]");
    }

    #[test]
    fn dotnet_numbers_unnamed_groups_first() {
        let out = tr("(?<n>a)(b)\\2", "pcre2", ".NET", "");
        assert_eq!(out.pattern, "(?<n>a)(b)\\1");
        assert!(out.rewrites[0].contains("renumbered"));
        assert_eq!(t("(?<n>a)(b)\\1", ".NET", "pcre2"), "(?<n>a)(b)\\2");
    }

    #[test]
    fn ruby_rejects_numbered_references_with_named_groups() {
        assert!(translate("(?<n>a)(b)\\2", "pcre2", "ruby", "").is_err());
        assert_eq!(t("(a)\\1", "pcre2", "ruby"), "(a)\\1");
    }

    #[test]
    fn comments_are_dropped_and_quotes_expanded() {
        assert_eq!(t("a(?#note)b", "pcre2", "javascript"), "ab");
        assert_eq!(t("\\Qa.b\\E", "pcre2", "python"), "a\\.b");
    }

    #[test]
    fn backreference_before_a_digit_stays_unambiguous() {
        assert_eq!(t("(a)\\1(?:0)", "pcre2", "java"), "(a)\\1(?:0)");
        assert_eq!(t("(a)\\g{1}0", "pcre2", "java"), "(a)(?:\\1)0");
    }

    #[test]
    fn missing_features_are_refused_with_a_reason() {
        let err = translate("(?<=a)b", "pcre2", "go", "").unwrap_err();
        assert!(err.contains("not supported by go"), "{err}");
        assert!(translate("(?>a)b", "pcre2", "javascript", "").unwrap_err().contains("not supported by javascript"));
        assert!(translate("a\\Kb", "pcre2", "python", "").is_err());
        assert!(translate("\\p{L}", "pcre2", "python", "").is_err());
    }

    #[test]
    fn source_constructs_with_a_different_meaning_are_refused() {
        assert!(translate("\\Aa", "javascript", "pcre2", "").unwrap_err().contains("differently"));
    }

    #[test]
    fn space_shorthands_keep_their_meaning() {
        assert_eq!(t("\\h", "pcre2", "java"), "\\h");
        assert_eq!(t("a\\hb", "pcre2", "python"), "a[\\t \u{A0}\u{1680}\u{180E}\u{2000}-\u{200A}\u{202F}\u{205F}\u{3000}]b");
        assert_eq!(t("\\H", "pcre2", "go"), "[^\\t \u{A0}\u{1680}\u{180E}\u{2000}-\u{200A}\u{202F}\u{205F}\u{3000}]");
        assert_eq!(t("\\h+", "ruby", "pcre2"), "[0-9A-Fa-f]+");
        assert_eq!(t("\\v", "pcre2", "javascript"), "[\\n\\x0B\\f\\r\u{85}\u{2028}\u{2029}]");
        assert_eq!(t("\\v", "python", "pcre2"), "\\x0B");
        assert_eq!(t("\\v", "python", "javascript"), "\\v");
    }

    #[test]
    fn linebreak_is_atomic_where_possible() {
        assert_eq!(t("a\\Rb", "pcre2", "ruby"), "a\\Rb");
        assert_eq!(t("\\R", "pcre2", "python"), "(?>\\r\\n|[\\n\\x0B\\f\\r\u{85}\u{2028}\u{2029}])");
        let js = tr("\\R", "pcre2", "javascript", "");
        assert_eq!(js.pattern, "(?:\\r\\n|[\\n\\x0B\\f\\r\u{85}\u{2028}\u{2029}])");
        assert!(!js.warnings.is_empty());
    }

    #[test]
    fn relative_backreferences_resolve_to_absolute_numbers() {
        assert_eq!(t("(a)(b)\\g{-1}", "pcre2", "perl"), "(a)(b)\\g{-1}");
        assert_eq!(t("(a)(b)\\g{-1}", "pcre2", "javascript"), "(a)(b)\\2");
        assert_eq!(t("(a)(b)\\g{-2}", "pcre2", "python"), "(a)(b)\\1");
        assert_eq!(t("(a)(b)\\g{-1}", "pcre2", "ruby"), "(a)(b)\\k<-1>");
        assert_eq!(t("(a)\\k<-1>", "ruby", "java"), "(a)\\1");
        assert!(translate("(a)\\g{-2}", "pcre2", "java", "").is_err());
    }

    #[test]
    fn assertion_conditionals_are_kept_where_supported() {
        assert_eq!(t("(?(?=a)ab|cd)", "pcre2", ".NET"), "(?(?=a)ab|cd)");
        assert!(translate("(?(?=a)ab|cd)", "pcre2", "python", "").unwrap_err().contains("assertion"));
    }

    #[test]
    fn recursion_uses_each_flavors_spelling() {
        assert_eq!(t("a(?R)?b", "pcre2", "ruby"), "a\\g<0>?b");
        assert_eq!(t("a\\g<0>?b", "ruby", "perl"), "a(?R)?b");
        assert_eq!(t("(a|b(?1)c)", "perl", "ruby"), "(a|b\\g<1>c)");
        assert_eq!(t("(?<p>a|b\\g<p>c)", "ruby", "pcre2"), "(?<p>a|b(?&p)c)");
        assert!(translate("a(?R)?b", "pcre2", "java", "").is_err());
    }

    #[test]
    fn multiline_anchors_keep_the_sources_line_breaks() {
        // Java breaks lines at \r too and counts \r\n as one; PCRE2 breaks only at \n.
        let to_js = tr("^b$", "pcre2", "javascript", "m");
        assert_eq!(to_js.pattern, "(?:(?<![\\s\\S])|(?<=[\\n])(?=[\\s\\S]))b(?:(?![\\s\\S])|(?=[\\n]))");
        let from_java = tr("^", "java", "pcre2", "m");
        assert!(from_java.pattern.contains("(?!(?<=\\r)\\n)"), "{}", from_java.pattern);
        // Same rules: plain anchors.
        assert_eq!(tr("^b$", "pcre2", "perl", "m").pattern, "^b$");
        // No lookarounds in Go: keep its own anchor, with a warning.
        let go = tr("^b", "javascript", "go", "m");
        assert_eq!(go.pattern, "^b");
        assert!(!go.warnings.is_empty());
    }

    #[test]
    fn a_shorthand_with_its_negation_stays_every_character() {
        // Java's \s is ASCII, but [\s\S] is still every character.
        assert_eq!(t("a[\\s\\S]b", "java", "pcre2"), "a[\\s\\S]b");
        assert_eq!(t("[\\d\\D]", "javascript", "python"), "[\\d\\D]");
    }

    #[test]
    fn runtime_flags_are_translated_too() {
        let ruby = tr("^b$", "pcre2", "ruby", "m");
        assert_eq!((ruby.pattern.as_str(), ruby.flags.as_str()), ("^b$", ""));
        let js = tr("a b", "pcre2", "javascript", "x");
        assert_eq!((js.pattern.as_str(), js.flags.as_str()), ("ab", ""));
        assert_eq!(tr("a\\ b", "pcre2", "javascript", "x").pattern, "a b");
        assert_eq!(tr("a", "pcre2", "java", "imsx").flags, "imsx");
    }

    #[test]
    fn unportable_class_escapes_are_written_as_characters() {
        assert_eq!(t(r"[\u200B-\u200D]", "javascript", "perl"), "[\u{200B}-\u{200D}]");
        assert_eq!(t(r"[\x{1F300}-\x{1FAFF}]", "pcre2", "python"), "[\u{1F300}-\u{1FAFF}]");
        assert_eq!(t(r"[\xA0]", "pcre2", "ruby"), "[\u{A0}]");
        assert_eq!(t(r"[\x41-\x5A]", "pcre2", "ruby"), r"[\x41-\x5A]");
    }

    #[test]
    fn utf16_classes_refuse_astral_characters() {
        assert!(translate(r"[\x{1F300}-\x{1FAFF}]", "pcre2", "javascript", "").is_err());
        assert!(translate("[🚀]", "pcre2", ".NET", "").is_err());
        assert!(translate("[🚀]", "pcre2", "java", "").is_ok());
    }

    #[test]
    fn word_boundaries_keep_unicode_meaning() {
        assert_eq!(t("\\bx\\B", "pcre2", "java"), "(?U:\\b)x(?U:\\B)");
        assert_eq!(t("\\bx", "java", "pcre2"), "\\bx");
        assert_eq!(t("\\bx", "pcre2", "go"), "\\bx");
        assert!(!tr("\\bx", "pcre2", "go", "").warnings.is_empty());
    }

    #[test]
    fn python_lookbehind_keeps_one_width() {
        assert_eq!(t("(?<=ab|c)x", "pcre2", "python"), "(?:(?<=ab)|(?<=c))x");
        assert_eq!(t("(?<!ab|c)x", "pcre2", "python"), "(?:(?<!ab)(?<!c))x");
        assert_eq!(t("(?<=ab|cd)x", "pcre2", "python"), "(?<=ab|cd)x");
        assert!(translate("(?<=a+)x", "javascript", "python", "").is_err());
    }

    #[test]
    fn scripts_follow_the_target() {
        assert_eq!(t(r"\p{Greek}+", "pcre2", "java"), r"\p{IsGreek}+");
        assert_eq!(t(r"\p{IsGreek}", "java", "go"), r"\p{Greek}");
        assert!(translate(r"\p{Greek}", "pcre2", ".NET", "").is_err());
    }

    #[test]
    fn posix_refuses_nul() {
        assert!(translate(r"[^\x00-\x7F]", "pcre2", "posix", "").is_err());
    }

    #[test]
    fn unknown_flavors_are_errors() {
        assert!(translate("a", "cobol", "javascript", "").is_err());
        assert!(translate("a", "javascript", "cobol", "").is_err());
    }
}
