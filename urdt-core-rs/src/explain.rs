//! Plain-language explanations: the pattern's structure, one node per part,
//! each with a description of what it matches in the chosen flavor and notes
//! on where other flavors differ. The notes come from the two measured tables
//! (features.rs and semantics.rs), so they say what the engines really do.

use crate::features::{support, Feature, Support};
use crate::semantics::{semantics, Semantics, Space};
use crate::syntax::{self, Node, Token};
use crate::transpile::FLAVORS;
use serde::Serialize;

#[derive(Serialize, Debug, Clone)]
pub struct Explained {
    /// The part of the pattern this node covers, as written.
    pub text: String,
    /// UTF-16 offsets `[start, end)` in the pattern.
    pub span: [usize; 2],
    pub description: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Explained>,
}

#[derive(Serialize, Debug)]
pub struct Explanation {
    pub pattern: String,
    pub flavor: String,
    pub flags: String,
    /// The top-level parts of the pattern, in order.
    pub parts: Vec<Explained>,
}

/// A parse failure: message and UTF-16 index.
pub type Failure = (String, usize);

pub fn explain(pattern: &str, flavor: &str, flags: &str) -> Result<Explanation, Failure> {
    let Some(sem) = semantics(flavor) else {
        return Err((format!("unknown flavor '{flavor}'; expected one of {FLAVORS:?}"), 0));
    };
    let parsed = syntax::parse_for(pattern, flavor, flags.contains('x')).map_err(|e| (e.message, e.index))?;

    let mut groups = Vec::new();
    collect_groups(&parsed.ast, &mut groups);
    let mut group_starts = Vec::new();
    collect_group_starts(&parsed.ast, &mut group_starts);
    let mut explainer = Explainer {
        pattern,
        offsets: utf16_to_byte(pattern),
        flavor,
        sem,
        multiline: flags.contains('m'),
        dotall: flags.contains('s'),
        groups,
        group_starts,
    };

    let mut parts = match &parsed.ast.token {
        Token::Concat(items) => explainer.sequence(items),
        _ => vec![explainer.node(&parsed.ast)],
    };
    for (feature, span) in &parsed.features {
        if let Some(note) = feature_note(*feature) {
            attach(&mut parts, *span, note);
        }
    }
    // Each distinct note is shown once, at its first occurrence.
    dedupe_notes(&mut parts, &mut Vec::new());
    Ok(Explanation { pattern: pattern.to_string(), flavor: flavor.to_string(), flags: flags.to_string(), parts })
}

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

/// (UTF-16 offset, byte offset) at every character boundary, plus the end.
fn utf16_to_byte(pattern: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::with_capacity(pattern.len() + 1);
    let mut utf16 = 0;
    for (byte, c) in pattern.char_indices() {
        out.push((utf16, byte));
        utf16 += c.len_utf16();
    }
    out.push((utf16, pattern.len()));
    out
}

fn dedupe_notes(nodes: &mut [Explained], seen: &mut Vec<String>) {
    for node in nodes.iter_mut() {
        node.notes.retain(|note| {
            if seen.contains(note) {
                false
            } else {
                seen.push(note.clone());
                true
            }
        });
        dedupe_notes(&mut node.children, seen);
    }
}

/// Put `note` on the deepest node whose span contains `span`.
fn attach(nodes: &mut [Explained], span: [usize; 2], note: String) -> bool {
    for node in nodes.iter_mut() {
        if node.span[0] <= span[0] && span[1] <= node.span[1] {
            if !attach(&mut node.children, span, note.clone()) && !node.notes.contains(&note) {
                node.notes.push(note);
            }
            return true;
        }
    }
    false
}

fn list(flavors: &[&str]) -> String {
    flavors.join(", ")
}

fn flavors_where(predicate: impl Fn(&Semantics) -> bool) -> Vec<&'static str> {
    FLAVORS.iter().copied().filter(|f| semantics(f).is_some_and(&predicate)).collect()
}

/// "not supported in go, rust; javascript reads it differently", or None if every flavor supports it.
fn feature_note(feature: Feature) -> Option<String> {
    let with = |wanted: Support| -> Vec<&str> {
        FLAVORS.iter().copied().filter(|f| support(f, feature) == Some(wanted)).collect()
    };
    let rejected = with(Support::Rejected);
    let different = with(Support::DifferentMeaning);
    let mut parts = Vec::new();
    if !rejected.is_empty() {
        parts.push(format!("not supported in {}", list(&rejected)));
    }
    if !different.is_empty() {
        let verb = if different.len() == 1 { "reads" } else { "read" };
        parts.push(format!("{} {verb} it differently", list(&different)));
    }
    (!parts.is_empty()).then(|| format!("{}: {}", feature.describe(), parts.join("; ")))
}

fn quoted(s: &str) -> String {
    format!("{s:?}")
}

fn char_name(c: char) -> String {
    match c {
        '\n' => "a newline".to_string(),
        '\r' => "a carriage return".to_string(),
        '\t' => "a tab".to_string(),
        ' ' => "a space".to_string(),
        '\u{85}' => "U+0085 (next line)".to_string(),
        '\u{2028}' => "U+2028 (line separator)".to_string(),
        '\u{2029}' => "U+2029 (paragraph separator)".to_string(),
        '"' => "a double quote".to_string(),
        '\'' => "a single quote".to_string(),
        c if c.is_control() => format!("the control character U+{:04X}", c as u32),
        c => quoted(&c.to_string()),
    }
}

fn join_with(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} {word} {b}"),
        [rest @ .., last] => format!("{}, {word} {last}", rest.join(", ")),
    }
}

fn join_or(items: &[String]) -> String {
    join_with(items, "or")
}

fn join_and(items: &[String]) -> String {
    join_with(items, "and")
}

fn count_phrase(min: u32, max: Option<u32>) -> String {
    match (min, max) {
        (0, None) => "zero or more times".to_string(),
        (1, None) => "one or more times".to_string(),
        (0, Some(1)) => "optionally".to_string(),
        (1, Some(1)) => "exactly once".to_string(),
        (n, Some(m)) if n == m => format!("exactly {n} times"),
        (n, None) => format!("{n} or more times"),
        (n, Some(m)) => format!("between {n} and {m} times"),
    }
}

fn flag_name(flag: char, flavor: &str) -> String {
    match (flavor, flag) {
        ("ruby", 'm') | (_, 's') => "dot matches newline".to_string(),
        (_, 'i') => "ignore case".to_string(),
        (_, 'm') => "^ and $ match at line breaks".to_string(),
        (_, 'x') => "ignore whitespace and # comments".to_string(),
        (_, other) => format!("flag '{other}'"),
    }
}

fn flags_phrase(raw: &str, flavor: &str) -> String {
    let (on, off) = raw.split_once('-').unwrap_or((raw, ""));
    let names = |letters: &str| letters.chars().map(|c| flag_name(c, flavor)).collect::<Vec<_>>();
    let mut parts = Vec::new();
    if !on.is_empty() {
        parts.push(format!("turn on {}", join_and(&names(on))));
    }
    if !off.is_empty() {
        parts.push(format!("turn off {}", join_and(&names(off))));
    }
    parts.join(", ")
}

fn property_name(name: &str) -> String {
    let known = match name {
        "L" => "a letter",
        "Lu" => "an uppercase letter",
        "Ll" => "a lowercase letter",
        "Lt" => "a titlecase letter",
        "M" => "a mark",
        "N" => "a number",
        "Nd" => "a decimal digit",
        "P" => "punctuation",
        "S" => "a symbol",
        "Z" => "a separator",
        "Zs" => "a space separator",
        _ => "",
    };
    if known.is_empty() {
        format!("a character with Unicode property {name}")
    } else {
        format!("{known} (Unicode {name})")
    }
}

fn posix_name(name: &str) -> String {
    let (negated, name) = name.strip_prefix('^').map_or((false, name), |n| (true, n));
    let what = match name {
        "alpha" => "a letter",
        "digit" => "a digit",
        "alnum" => "a letter or digit",
        "upper" => "an uppercase letter",
        "lower" => "a lowercase letter",
        "space" => "whitespace",
        "blank" => "a space or tab",
        "punct" => "punctuation",
        "xdigit" => "a hexadecimal digit",
        "word" => "a word character",
        "cntrl" => "a control character",
        "print" => "a printable character",
        "graph" => "a visible character",
        _ => "a character in that class",
    };
    if negated {
        format!("not {what} ([:^{name}:])")
    } else {
        format!("{what} ([:{name}:])")
    }
}

struct Explainer<'a> {
    pattern: &'a str,
    offsets: Vec<(usize, usize)>,
    flavor: &'a str,
    sem: &'static Semantics,
    multiline: bool,
    dotall: bool,
    groups: Vec<(u32, Option<String>)>,
    group_starts: Vec<usize>,
}

impl Explainer<'_> {
    fn text(&self, span: [usize; 2]) -> String {
        let byte = |u: usize| -> usize {
            match self.offsets.binary_search_by_key(&u, |&(utf16, _)| utf16) {
                Ok(i) => self.offsets[i].1,
                Err(i) => self.offsets.get(i.saturating_sub(1)).map_or(0, |&(_, b)| b),
            }
        };
        self.pattern.get(byte(span[0])..byte(span[1])).unwrap_or("").to_string()
    }

    fn leaf(&self, node: &Node, description: String) -> Explained {
        Explained { text: self.text(node.span), span: node.span, description, notes: Vec::new(), children: Vec::new() }
    }

    fn parent(&self, node: &Node, description: String, children: Vec<Explained>) -> Explained {
        Explained { children, ..self.leaf(node, description) }
    }

    /// Explain items in sequence, merging runs of plain characters into one part.
    fn sequence(&mut self, items: &[Node]) -> Vec<Explained> {
        let mut out: Vec<Explained> = Vec::new();
        let mut run: Option<(usize, usize, String)> = None;
        let flush = |run: &mut Option<(usize, usize, String)>, out: &mut Vec<Explained>, me: &Self| {
            if let Some((start, end, chars)) = run.take() {
                let description = if chars.chars().count() == 1 {
                    format!("the character {}", char_name(chars.chars().next().unwrap_or(' ')))
                } else {
                    format!("the text {}", quoted(&chars))
                };
                out.push(Explained {
                    text: me.text([start, end]),
                    span: [start, end],
                    description,
                    notes: Vec::new(),
                    children: Vec::new(),
                });
            }
        };
        for item in items {
            if let Token::Literal(c) = item.token {
                match &mut run {
                    Some((_, end, chars)) if *end == item.span[0] => {
                        *end = item.span[1];
                        chars.push(c);
                    }
                    _ => {
                        flush(&mut run, &mut out, self);
                        run = Some((item.span[0], item.span[1], c.to_string()));
                    }
                }
                continue;
            }
            flush(&mut run, &mut out, self);
            out.push(self.node(item));
        }
        flush(&mut run, &mut out, self);
        out
    }

    /// Children of a group-like node: a sequence is listed part by part.
    fn body(&mut self, inner: &Node) -> Vec<Explained> {
        match &inner.token {
            Token::Concat(items) => self.sequence(items),
            Token::Empty => Vec::new(),
            _ => vec![self.node(inner)],
        }
    }

    fn display_number(&self, index: u32) -> Option<u32> {
        let has_named = self.groups.iter().any(|(_, n)| n.is_some());
        let named = self.groups.iter().any(|(i, n)| *i == index && n.is_some());
        if self.sem.named_groups_disable_numbered && has_named && !named {
            return None;
        }
        let order: Vec<u32> = if self.sem.unnamed_groups_numbered_first {
            let unnamed = self.groups.iter().filter(|(_, n)| n.is_none()).map(|(i, _)| *i);
            unnamed.chain(self.groups.iter().filter(|(_, n)| n.is_some()).map(|(i, _)| *i)).collect()
        } else {
            self.groups.iter().map(|(i, _)| *i).collect()
        };
        order.iter().position(|&i| i == index).map(|p| p as u32 + 1)
    }

    fn node(&mut self, node: &Node) -> Explained {
        match &node.token {
            Token::Empty => self.leaf(node, "nothing (matches the empty string)".to_string()),
            Token::Literal(c) => self.leaf(node, format!("the character {}", char_name(*c))),
            Token::Dot => self.dot(node),
            Token::Class(items) => self.class(node, items, false),
            Token::NegatedClass(items) => self.class(node, items, true),
            Token::Assertion(text) => self.assertion(node, text),
            Token::KeepOut => self.leaf(node, "reset the match start: only what follows is reported as the match".to_string()),
            Token::Quantifier { min, max, greedy, possessive, inner } => {
                let mut count = count_phrase(*min, *max);
                if !greedy {
                    count.push_str(", as few times as possible");
                }
                if *possessive {
                    count.push_str(", never giving any back (possessive)");
                }
                let inner = self.node(inner);
                if inner.children.is_empty() {
                    // Fold a repeated single item into one line: "a digit, exactly 4 times".
                    Explained {
                        text: self.text(node.span),
                        span: node.span,
                        description: format!("{}, {count}", inner.description),
                        notes: inner.notes,
                        children: Vec::new(),
                    }
                } else {
                    self.parent(node, format!("{count}:"), vec![inner])
                }
            }
            Token::CaptureGroup { index, name, inner } => {
                let children = self.body(inner);
                let description = match (self.display_number(*index), name) {
                    (Some(n), Some(name)) => format!("capture group {n}, named {}", quoted(name)),
                    (Some(n), None) => format!("capture group {n}"),
                    (None, _) => format!(
                        "a group that does not capture: in {}, plain groups don't capture when named groups exist",
                        self.flavor
                    ),
                };
                self.parent(node, description, children)
            }
            Token::Group { flags: None, inner } => {
                let children = self.body(inner);
                self.parent(node, "a group (not captured)".to_string(), children)
            }
            Token::Group { flags: Some(flags), inner } => {
                let (multiline, dotall) = (self.multiline, self.dotall);
                self.apply_flags(flags);
                let children = self.body(inner);
                (self.multiline, self.dotall) = (multiline, dotall);
                self.parent(node, format!("a group that will {} inside it", flags_phrase(flags, self.flavor)), children)
            }
            Token::Lookaround { ahead, negated, inner } => {
                let what = match (ahead, negated) {
                    (true, false) => "followed by (lookahead, not part of the match)",
                    (true, true) => "not followed by (negative lookahead)",
                    (false, false) => "preceded by (lookbehind, not part of the match)",
                    (false, true) => "not preceded by (negative lookbehind)",
                };
                let children = self.body(inner);
                self.parent(node, format!("{what}:"), children)
            }
            Token::AtomicGroup(inner) => {
                let children = self.body(inner);
                self.parent(node, "an atomic group: once it matches, the engine never backtracks into it".to_string(), children)
            }
            Token::Backreference { index: Some(n), .. } => {
                let mut part = self.leaf(node, format!("the same text that group {n} matched"));
                if self.flavor == "posix" {
                    part.notes.push("\\1 in POSIX ERE: musl accepts it but it never matches; GNU grep -E supports it".to_string());
                }
                if self.groups.iter().any(|(_, name)| name.is_some()) {
                    part.notes.push(
                        "numbered reference with named groups present: .NET numbers unnamed groups first, \
                         and ruby rejects numbered references here"
                            .to_string(),
                    );
                }
                part
            }
            Token::Backreference { name, .. } => {
                let name = name.clone().unwrap_or_default();
                let description = match name.strip_prefix('-').and_then(|n| n.parse::<usize>().ok()) {
                    Some(back) => {
                        let opened = self.group_starts.iter().filter(|&&s| s < node.span[0]).count();
                        match opened.checked_sub(back.saturating_sub(1)).filter(|&g| g >= 1) {
                            Some(group) => format!("the same text that group {group} matched (counting {back} back)"),
                            None => format!("a relative reference {back} groups back, to a group that does not exist"),
                        }
                    }
                    None => format!("the same text that group {} matched", quoted(&name)),
                };
                self.leaf(node, description)
            }
            Token::Conditional { condition, assertion, yes, no } => {
                let test = match condition.parse::<u32>() {
                    Ok(n) => format!("group {n} matched"),
                    Err(_) if condition == "assertion" => "this assertion holds".to_string(),
                    Err(_) => format!("group {} matched", quoted(condition.trim_matches(|c| matches!(c, '<' | '>' | '\'')))),
                };
                let mut children = Vec::new();
                if let Some(assertion) = assertion {
                    let mut test_part = self.node(assertion);
                    test_part.description = format!("the test: {}", test_part.description);
                    children.push(test_part);
                }
                let mut then = self.node(yes);
                then.description = format!("then: {}", then.description);
                children.push(then);
                if let Some(no) = no {
                    let mut otherwise = self.node(no);
                    otherwise.description = format!("otherwise: {}", otherwise.description);
                    children.push(otherwise);
                }
                self.parent(node, format!("if {test}:"), children)
            }
            Token::Recursion(target) => {
                let description = match target.as_str() {
                    "R" | "0" => "the whole pattern again (recursion)".to_string(),
                    t if t.chars().all(|c| c.is_ascii_digit() || c == '+' || c == '-') => {
                        format!("group {t}'s pattern again (subroutine call)")
                    }
                    t => format!("group {}'s pattern again (subroutine call)", quoted(t)),
                };
                self.leaf(node, description)
            }
            Token::InlineFlags(flags) => {
                self.apply_flags(flags);
                self.leaf(node, format!("{} for the rest of the pattern", flags_phrase(flags, self.flavor)))
            }
            Token::FlavorSpecific(text) => {
                let what = match text.as_str() {
                    "\\=" => "the position of point (in a buffer; a string has none)".to_string(),
                    "\\_<" => "the start of a symbol".to_string(),
                    "\\_>" => "the end of a symbol".to_string(),
                    t if t.starts_with("\\s") => format!("a character with syntax class {}", quoted(&t[2..])),
                    t if t.starts_with("\\S") => format!("a character without syntax class {}", quoted(&t[2..])),
                    t if t.starts_with("\\c") => format!("a character in category {}", quoted(&t[2..])),
                    t if t.starts_with("\\C") => format!("a character not in category {}", quoted(&t[2..])),
                    t => format!("the {} construct {t}", self.flavor),
                };
                let mut part = self.leaf(node, what);
                part.notes.push(format!("{text}: {} only; no other flavor has it", self.flavor));
                part
            }
            Token::Comment(text) => self.leaf(node, format!("a comment, ignored: {}", quoted(text))),
            Token::Alternation(branches) => {
                let children = branches
                    .iter()
                    .map(|b| match &b.token {
                        Token::Concat(items) => {
                            let parts = self.sequence(items);
                            if parts.len() == 1 {
                                parts.into_iter().next().unwrap_or_else(|| self.leaf(b, String::new()))
                            } else {
                                self.parent(b, "in sequence:".to_string(), parts)
                            }
                        }
                        _ => self.node(b),
                    })
                    .collect::<Vec<_>>();
                let mut part = self.parent(node, format!("one of {} alternatives:", children.len()), children);
                if self.sem.leftmost_longest {
                    part.notes.push(format!(
                        "|: {} takes whichever alternative gives the longest match; backtracking flavors take the first that succeeds",
                        self.flavor
                    ));
                }
                part
            }
            Token::Concat(items) => {
                let parts = self.sequence(items);
                self.parent(node, "in sequence:".to_string(), parts)
            }
        }
    }

    fn apply_flags(&mut self, raw: &str) {
        let (on, off) = raw.split_once('-').unwrap_or((raw, ""));
        for (letters, value) in [(on, true), (off, false)] {
            for c in letters.chars() {
                match (self.flavor, c) {
                    ("ruby", 'm') | (_, 's') => self.dotall = value,
                    (_, 'm') => self.multiline = value,
                    _ => {}
                }
            }
        }
    }

    fn dot(&self, node: &Node) -> Explained {
        if self.sem.newline_flag_restricts {
            return if self.multiline {
                let mut part = self.leaf(node, "any character except a newline".to_string());
                part.notes.push(".: under m (REG_NEWLINE), posix's . and [^…] never match a newline".to_string());
                part
            } else {
                let mut part = self.leaf(node, "any character, including line breaks".to_string());
                part.notes.push(".: posix's . matches newlines too, unless m (REG_NEWLINE) is on".to_string());
                part
            };
        }
        if self.dotall {
            return self.leaf(node, "any character, including line breaks".to_string());
        }
        let excluded: Vec<String> = self.sem.dot_excludes.chars().map(char_name).collect();
        let mut part = self.leaf(node, format!("any character except {}", join_or(&excluded)));
        let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
        for flavor in FLAVORS {
            let Some(s) = semantics(flavor) else { continue };
            if s.newline_flag_restricts {
                continue; // follows m instead of s; described on its own
            }
            match groups.iter_mut().find(|(set, _)| *set == s.dot_excludes) {
                Some((_, members)) => members.push(flavor),
                None => groups.push((s.dot_excludes, vec![*flavor])),
            }
        }
        // Described relative to the common case, where only \n is excluded; that case first.
        groups.sort_by_key(|(set, _)| *set != "\n");
        let described: Vec<String> = groups
            .iter()
            .map(|(set, members)| {
                if *set == "\n" {
                    return format!("only a newline is excluded in {}", list(members));
                }
                let extra: Vec<String> = set.chars().filter(|c| *c != '\n').map(char_name).collect();
                let verb = if members.len() == 1 { "also excludes" } else { "also exclude" };
                format!("{} {verb} {}", list(members), join_and(&extra))
            })
            .collect();
        let restricted = flavors_where(|s| s.newline_flag_restricts);
        part.notes.push(format!(
            ".: {}; in {} it matches everything unless m",
            described.join("; "),
            list(&restricted)
        ));
        part
    }

    fn assertion(&self, node: &Node, text: &str) -> Explained {
        let line_based = self.sem.anchors_always_multiline || self.multiline;
        let end_or_newline = "the end of the text, or just before a final newline";
        let line_note = || {
            let mut groups: Vec<(&str, bool, Vec<&str>)> = Vec::new();
            for flavor in FLAVORS {
                let Some(s) = semantics(flavor) else { continue };
                match groups.iter_mut().find(|(b, c, _)| *b == s.line_breaks && *c == s.crlf_single_break) {
                    Some((_, _, members)) => members.push(flavor),
                    None => groups.push((s.line_breaks, s.crlf_single_break, vec![*flavor])),
                }
            }
            groups.sort_by_key(|(b, _, _)| *b != "\n");
            let described: Vec<String> = groups
                .iter()
                .map(|(breaks, crlf, members)| {
                    if *breaks == "\n" {
                        return format!("lines end only at a newline in {}", list(members));
                    }
                    let extra: Vec<String> = breaks.chars().filter(|c| *c != '\n').map(char_name).collect();
                    let crlf = if *crlf { ", and \\r\\n counts as one break" } else { "" };
                    let verb = if members.len() == 1 { "also ends" } else { "also end" };
                    format!("{} {verb} lines at {}{crlf}", list(members), join_and(&extra))
                })
                .collect();
            format!("^ and $ under m: {}", described.join("; "))
        };
        let (description, note) = match text {
            "^" if line_based => {
                let after: Vec<String> = self.sem.line_breaks.chars().map(char_name).collect();
                (format!("the start of a line (after {})", join_or(&after)), Some(line_note()))
            }
            "^" => (
                "the start of the text".to_string(),
                Some("^: ruby's ^ also matches after every line break".to_string()),
            ),
            "$" if line_based => {
                let before: Vec<String> = self.sem.line_breaks.chars().map(char_name).collect();
                (format!("the end of a line (before {})", join_or(&before)), Some(line_note()))
            }
            "$" => {
                let description = if self.sem.dollar_before_final_newline { end_or_newline } else { "the very end of the text" };
                let before = flavors_where(|s| s.dollar_before_final_newline && !s.anchors_always_multiline);
                let end = flavors_where(|s| !s.dollar_before_final_newline);
                (
                    description.to_string(),
                    Some(format!(
                        "$: also matches before a final newline in {}; only at the very end in {}; at every line end in ruby",
                        list(&before),
                        list(&end)
                    )),
                )
            }
            "\\A" => ("the start of the text".to_string(), None),
            "\\z" => ("the very end of the text".to_string(), None),
            "\\Z" if self.flavor == "python" => (
                "the very end of the text".to_string(),
                Some("\\Z: in python it means the very end; elsewhere it also allows a final newline".to_string()),
            ),
            "\\Z" => (end_or_newline.to_string(), None),
            "\\b" | "\\B" if self.flavor == "posix" => (
                format!("the escape {text}, which is not portable POSIX"),
                Some(format!("{text}: musl and GNU read it differently; POSIX ERE has no word boundary")),
            ),
            "\\<" if self.flavor == "emacs" => ("the start of a word".to_string(), None),
            "\\>" if self.flavor == "emacs" => ("the end of a word".to_string(), None),
            "\\<" => ("the start of a word".to_string(), Some("\\<: a GNU and musl extension, not portable POSIX".to_string())),
            "\\>" => ("the end of a word".to_string(), Some("\\>: a GNU and musl extension, not portable POSIX".to_string())),
            "\\b" => ("a word boundary".to_string(), None),
            "\\B" => ("not a word boundary".to_string(), None),
            "\\G" => ("where the previous match ended".to_string(), None),
            other => (format!("the assertion {other}"), None),
        };
        let mut part = self.leaf(node, self.with_flavor_caveat(description, text));
        part.notes.extend(note);
        part
    }

    /// Append what the chosen flavor does differently, if anything.
    fn with_flavor_caveat(&self, description: String, text: &str) -> String {
        let feature = match text {
            "\\A" => Feature::StartOfText,
            "\\z" => Feature::EndOfText,
            "\\Z" => Feature::EndOfTextBeforeNewline,
            "\\G" => Feature::ContinueAnchor,
            _ => return description,
        };
        match support(self.flavor, feature) {
            Some(Support::Rejected) => format!("{description} (not valid in {})", self.flavor),
            Some(Support::DifferentMeaning) if !(self.flavor == "python" && text == "\\Z") => {
                format!("{description} (but {} reads it differently)", self.flavor)
            }
            _ => description,
        }
    }

    fn class(&self, node: &Node, items: &[String], negated: bool) -> Explained {
        let item_width: usize = items.first().map_or(0, |i| i.encode_utf16().count());
        let bare = !negated && items.len() == 1 && node.span[1] - node.span[0] == item_width;
        let described: Vec<String> = items.iter().map(|i| self.class_item(i)).collect();
        let description = if bare {
            described.first().cloned().unwrap_or_default()
        } else if negated {
            format!("one character other than {}", join_or(&described))
        } else if described.len() == 1 {
            format!("one character: {}", described[0])
        } else {
            format!("one character: {}", join_or(&described))
        };
        let mut part = self.leaf(node, description);
        for item in items {
            if let Some(note) = self.shorthand_note(item) {
                if !part.notes.contains(&note) {
                    part.notes.push(note);
                }
            }
        }
        part
    }

    fn class_item(&self, item: &str) -> String {
        let chars: Vec<char> = item.chars().collect();
        match item {
            "\\d" => return if self.sem.unicode_digit { "a digit (any script)" } else { "a digit (0-9)" }.to_string(),
            "\\D" => return "a character that is not a digit".to_string(),
            "\\w" => {
                return if self.sem.unicode_word { "a word character (letter, digit or _, any script)" } else { "a word character (A-Z, a-z, 0-9 or _)" }
                    .to_string()
            }
            "\\W" => return "a character that is not a word character".to_string(),
            "\\s" => return "whitespace".to_string(),
            "\\S" => return "a character that is not whitespace".to_string(),
            "\\h" if self.flavor == "ruby" => return "a hexadecimal digit (Ruby's \\h)".to_string(),
            "\\H" if self.flavor == "ruby" => return "a character that is not a hexadecimal digit".to_string(),
            "\\h" => return "horizontal whitespace (space, tab and Unicode spaces)".to_string(),
            "\\H" => return "a character that is not horizontal whitespace".to_string(),
            "\\v" if support(self.flavor, Feature::VerticalSpace) != Some(Support::Supported) => {
                return "the vertical-tab character (U+000B)".to_string()
            }
            "\\v" => return "vertical whitespace (a line-break character)".to_string(),
            "\\V" => return "a character that is not vertical whitespace".to_string(),
            "\\R" => return "a line break: \\r\\n, or any single line-break character".to_string(),
            _ => {}
        }
        if let Some(rest) = item.strip_prefix("\\p").or_else(|| item.strip_prefix("\\P")) {
            let name = rest.trim_matches(|c| c == '{' || c == '}');
            let described = property_name(name);
            return if item.starts_with("\\P") { format!("not {described}") } else { described };
        }
        if item.starts_with("[:") {
            return posix_name(item.trim_start_matches("[:").trim_end_matches(":]"));
        }
        if chars.len() == 3 && chars[1] == '-' {
            return format!("{} to {}", chars[0], chars[2]);
        }
        if chars.len() == 2 && chars[0] == '\\' {
            return char_name(chars[1]);
        }
        if chars.len() == 1 {
            return char_name(chars[0]);
        }
        item.to_string()
    }

    fn shorthand_note(&self, item: &str) -> Option<String> {
        let lower = item.strip_prefix('\\').filter(|r| r.len() == 1)?.to_ascii_lowercase();
        match lower.as_str() {
            "d" => Some(format!(
                "\\d: ASCII 0-9 only in {}; any Unicode decimal digit in {}",
                list(&flavors_where(|s| !s.unicode_digit)),
                list(&flavors_where(|s| s.unicode_digit))
            )),
            "w" => Some(format!(
                "\\w: ASCII letters, digits and _ only in {}; Unicode letters and digits in {}",
                list(&flavors_where(|s| !s.unicode_word)),
                list(&flavors_where(|s| s.unicode_word))
            )),
            "s" => Some(format!(
                "\\s: all Unicode whitespace in {}; javascript's set (no U+0085) in {}; ASCII only in {}; \
                 musl's set (U+0085, but no no-break spaces) in {}; glibc's set (no U+0085 or no-break spaces) in {}",
                list(&flavors_where(|s| s.space == Space::Unicode)),
                list(&flavors_where(|s| s.space == Space::JavaScript)),
                list(&flavors_where(|s| matches!(s.space, Space::Ascii(_)))),
                list(&flavors_where(|s| s.space == Space::Posix)),
                list(&flavors_where(|s| s.space == Space::Glibc))
            ) + &if flavors_where(|s| s.space == Space::Emacs).is_empty() {
                String::new()
            } else {
                format!("; Emacs's whitespace syntax (no vertical tab or U+0085) in {}", list(&flavors_where(|s| s.space == Space::Emacs)))
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(pattern: &str, flavor: &str) -> Vec<Explained> {
        explain(pattern, flavor, "").unwrap_or_else(|e| panic!("{pattern}: {e:?}")).parts
    }

    #[test]
    fn plain_characters_are_merged_into_text() {
        let p = parts("abc\\.d", "pcre2");
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].description, "the text \"abc.d\"");
        assert_eq!(p[0].text, "abc\\.d");
    }

    #[test]
    fn repeated_items_fold_into_one_line() {
        let p = parts("\\d{4}", "javascript");
        assert_eq!(p[0].description, "a digit (0-9), exactly 4 times");
        assert!(p[0].notes[0].starts_with("\\d: ASCII 0-9 only in javascript"));
    }

    #[test]
    fn groups_show_number_and_name_as_the_flavor_numbers_them() {
        let pcre2 = parts("(?<n>a)(b)", "pcre2");
        assert_eq!(pcre2[0].description, "capture group 1, named \"n\"");
        assert_eq!(pcre2[1].description, "capture group 2");
        let dotnet = parts("(?<n>a)(b)", ".NET");
        assert_eq!(dotnet[0].description, "capture group 2, named \"n\"");
        assert_eq!(dotnet[1].description, "capture group 1");
        assert!(parts("(?<n>a)(b)", "ruby")[1].description.contains("does not capture"));
    }

    #[test]
    fn anchors_are_described_in_the_flavors_own_terms() {
        assert_eq!(parts("a$", "go")[1].description, "the very end of the text");
        assert_eq!(parts("a$", "pcre2")[1].description, "the end of the text, or just before a final newline");
        assert_eq!(parts("^a", "ruby")[0].description, "the start of a line (after a newline)");
        assert_eq!(parts("a\\Z", "python")[1].description, "the very end of the text");
        assert!(parts("\\Aa", "javascript")[0].description.contains("javascript reads it differently"));
    }

    #[test]
    fn features_carry_notes_on_unsupported_flavors() {
        let p = parts("(?<=a)b", "pcre2");
        assert!(p[0].notes.iter().any(|n| n.contains("not supported in go, rust")), "{:?}", p[0].notes);
    }

    #[test]
    fn posix_wording() {
        assert_eq!(parts("a.b", "posix")[1].description, "any character, including line breaks");
        let m = explain("a.b", "posix", "m").unwrap().parts;
        assert_eq!(m[1].description, "any character except a newline");
        let alt = parts("a|ab", "posix");
        assert!(alt[0].notes[0].contains("longest"));
        // A backslash in a POSIX bracket is literal.
        assert_eq!(parts("[\\d]", "posix")[0].description, "one character: \"\\\\\" or \"d\"");
    }

    #[test]
    fn possessive_and_lazy_quantifiers_are_spelled_out() {
        assert_eq!(parts("a++", "pcre2")[0].description, "the character \"a\", one or more times, never giving any back (possessive)");
        assert_eq!(parts("a*?", "pcre2")[0].description, "the character \"a\", zero or more times, as few times as possible");
    }

    #[test]
    fn alternation_and_lookaround_have_children() {
        let p = parts("(cat|dog)(?=s)", "pcre2");
        assert_eq!(p[0].children[0].description, "one of 2 alternatives:");
        assert_eq!(p[0].children[0].children[1].description, "the text \"dog\"");
        assert_eq!(p[1].description, "followed by (lookahead, not part of the match):");
    }

    #[test]
    fn spans_and_text_use_utf16_offsets() {
        let p = parts("😀(a)", "pcre2");
        assert_eq!(p[0].span, [0, 2]);
        assert_eq!(p[1].text, "(a)");
        assert_eq!(p[1].span, [2, 5]);
    }

    #[test]
    fn new_constructs_are_described_in_the_flavors_terms() {
        assert_eq!(parts("\\h", "ruby")[0].description, "a hexadecimal digit (Ruby's \\h)");
        assert!(parts("\\h", "pcre2")[0].description.starts_with("horizontal whitespace"));
        assert_eq!(parts("\\v", "python")[0].description, "the vertical-tab character (U+000B)");
        assert_eq!(parts("(a)(b)\\g{-1}", "pcre2")[2].description, "the same text that group 2 matched (counting 1 back)");
        let conditional = &parts("(?(?=a)ab|cd)", "pcre2")[0];
        assert_eq!(conditional.children[0].description, "the test: followed by (lookahead, not part of the match):");
        let m = explain("^a", "javascript", "m").unwrap().parts;
        assert!(m[0].description.contains("a carriage return"), "{}", m[0].description);
        assert!(m[0].notes.iter().any(|n| n.contains("\\r\\n counts as one break")), "{:?}", m[0].notes);
    }

    #[test]
    fn a_repeated_note_is_shown_once() {
        let p = parts("\\d\\d", "javascript");
        assert_eq!(p[0].notes.len(), 1);
        assert!(p[1].notes.is_empty());
    }

    #[test]
    fn syntax_errors_and_unknown_flavors_fail_cleanly() {
        assert_eq!(explain("(ab", "pcre2", "").unwrap_err().1, 0);
        assert!(explain("a", "cobol", "").is_err());
    }
}
