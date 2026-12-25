//! Universal regex parser.
//!
//! Reads the union of syntax across every URDT flavor and produces one AST,
//! plus the list of syntax features the pattern uses. Whether a given flavor
//! accepts those features is decided separately, by the table in features.rs.
//!
//! The AST follows the spec's `RegexToken` shape (`tag = "type"`,
//! `content = "value"`) and adds variants for constructs the spec did not list.
//! Every node carries a `span` in UTF-16 code units, the same unit as match
//! indexes, so positions line up with JavaScript strings.
//!
//! Never panics on user input: every failure is a `ParseError` holding the
//! UTF-16 offset where it happened, and nesting is capped at `MAX_DEPTH`.

use crate::features::Feature;
use serde::Serialize;

pub const MAX_DEPTH: usize = 250;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Node {
    #[serde(flatten)]
    pub token: Token,
    /// UTF-16 offsets `[start, end)` of this node in the pattern.
    pub span: [usize; 2],
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", content = "value")]
pub enum Token {
    Empty,
    Literal(char),
    Dot,
    /// Class members as written, e.g. `["a-z", "\\d"]`. Shorthands such as `\d`
    /// outside brackets are a one-member class.
    Class(Vec<String>),
    NegatedClass(Vec<String>),
    /// `^`, `$`, `\b`, `\B`, `\A`, `\z`, `\Z`, `\G`.
    Assertion(String),
    KeepOut,
    Quantifier {
        min: u32,
        max: Option<u32>,
        greedy: bool,
        possessive: bool,
        inner: Box<Node>,
    },
    CaptureGroup {
        index: u32,
        name: Option<String>,
        inner: Box<Node>,
    },
    /// Non-capturing group, optionally with scoped flags such as `(?i:…)`.
    Group {
        flags: Option<String>,
        inner: Box<Node>,
    },
    Lookaround {
        ahead: bool,
        negated: bool,
        inner: Box<Node>,
    },
    AtomicGroup(Box<Node>),
    Backreference {
        index: Option<u32>,
        name: Option<String>,
    },
    Conditional {
        /// A group number or name, or "assertion" when `assertion` holds the lookaround.
        condition: String,
        assertion: Option<Box<Node>>,
        yes: Box<Node>,
        no: Option<Box<Node>>,
    },
    /// `(?R)`, `(?1)`, `(?P>name)`, `\g<name>`: the target as written.
    Recursion(String),
    InlineFlags(String),
    Comment(String),
    /// Syntax only one flavor has, kept as written, e.g. Emacs's `\s_` (symbol
    /// syntax) or `\=` (point). It cannot be translated.
    FlavorSpecific(String),
    Alternation(Vec<Node>),
    Concat(Vec<Node>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub message: String,
    /// UTF-16 offset in the pattern.
    pub index: usize,
}

#[derive(Debug)]
pub struct Parsed {
    pub ast: Node,
    /// Every feature the pattern uses, in order, with its UTF-16 span.
    pub features: Vec<(Feature, [usize; 2])>,
    pub groups: u32,
    /// Emacs's `\(?N:…\)` sets group numbers by hand.
    pub explicit_numbering: bool,
}

/// Parse `pattern`. `extended` starts the parser in `x` mode, where
/// whitespace and `#` comments between tokens are ignored.
#[cfg(test)]
pub fn parse(pattern: &str, extended: bool) -> Result<Parsed, ParseError> {
    parse_with(pattern, extended, false)
}

/// Parse `pattern` as `flavor` writes it. Every flavor shares one syntax except
/// POSIX ERE, where a backslash inside brackets is literal and `(` always
/// captures, and Emacs, where groups, alternation and intervals are written
/// `\( \)`, `\|` and `\{ \}`, and `( ) | { }` are literal.
pub fn parse_for(pattern: &str, flavor: &str, extended: bool) -> Result<Parsed, ParseError> {
    match flavor {
        "posix" => parse_with(pattern, false, true),
        "emacs" => {
            let mut p = Parser::new(pattern, false);
            p.emacs = true;
            p.finish()
        }
        _ => parse_with(pattern, extended, false),
    }
}

/// POSIX's RE_DUP_MAX: the largest repetition count regcomp accepts.
pub const POSIX_DUP_MAX: u32 = 255;

/// A character as a class member, escaped the way every Perl-style flavor reads it.
/// POSIX brackets are stored in this form too, so the rest of the core sees one syntax.
pub fn escape_class_char(c: char) -> String {
    match c {
        '\\' | ']' | '[' | '^' | '-' => format!("\\{c}"),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        _ if (c as u32) < 0x20 || c == '\u{7f}' => format!("\\x{:02X}", c as u32),
        _ => c.to_string(),
    }
}

fn parse_with(pattern: &str, extended: bool, posix: bool) -> Result<Parsed, ParseError> {
    let mut p = Parser::new(pattern, extended);
    p.posix = posix;
    p.finish()
}

type Result<T, E = ParseError> = std::result::Result<T, E>;

struct Parser {
    chars: Vec<char>,
    /// `utf16[i]` is the UTF-16 offset of `chars[i]`; the last entry is the total.
    utf16: Vec<usize>,
    pos: usize,
    depth: usize,
    groups: u32,
    extended: bool,
    /// POSIX ERE dialect (see `parse_for`).
    posix: bool,
    /// Emacs dialect (see `parse_for`).
    emacs: bool,
    explicit_numbering: bool,
    features: Vec<(Feature, [usize; 2])>,
}

impl Parser {
    fn new(pattern: &str, extended: bool) -> Self {
        let chars: Vec<char> = pattern.chars().collect();
        let mut utf16 = Vec::with_capacity(chars.len() + 1);
        let mut offset = 0;
        for c in &chars {
            utf16.push(offset);
            offset += c.len_utf16();
        }
        utf16.push(offset);
        Self { chars, utf16, pos: 0, depth: 0, groups: 0, extended, posix: false, emacs: false, explicit_numbering: false, features: Vec::new() }
    }

    fn finish(mut self) -> Result<Parsed> {
        let ast = self.parse_alternation()?;
        if self.pos < self.chars.len() {
            // Only an unmatched ')' stops the top-level alternation early.
            return self.error("unmatched closing parenthesis", self.pos);
        }
        Ok(Parsed { ast, features: self.features, groups: self.groups, explicit_numbering: self.explicit_numbering })
    }

    // ---- small helpers -------------------------------------------------

    /// At the structural `|` or `)`: written `\|` and `\)` in Emacs.
    fn at_structural(&self, c: char) -> bool {
        if self.emacs {
            self.peek() == Some('\\') && self.peek_at(1) == Some(c)
        } else {
            self.peek() == Some(c)
        }
    }

    fn eat_structural(&mut self, c: char) -> bool {
        if !self.at_structural(c) {
            return false;
        }
        self.pos += if self.emacs { 2 } else { 1 };
        true
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn offset(&self, char_index: usize) -> usize {
        let last = self.utf16.len().saturating_sub(1);
        self.utf16.get(char_index.min(last)).copied().unwrap_or(0)
    }

    fn span(&self, start: usize) -> [usize; 2] {
        [self.offset(start), self.offset(self.pos)]
    }

    fn node(&self, token: Token, start: usize) -> Node {
        Node { token, span: self.span(start) }
    }

    fn feature(&mut self, feature: Feature, start: usize) {
        let span = self.span(start);
        self.features.push((feature, span));
    }

    fn error<T>(&self, message: impl Into<String>, at: usize) -> Result<T> {
        Err(ParseError { message: message.into(), index: self.offset(at) })
    }

    fn text(&self, from: usize, to: usize) -> String {
        self.chars.get(from..to).map(|s| s.iter().collect()).unwrap_or_default()
    }

    /// In `x` mode, skip whitespace and `#` comments between tokens.
    fn skip_trivia(&mut self) {
        if !self.extended {
            return;
        }
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else if c == '#' {
                while let Some(c) = self.peek() {
                    self.pos += 1;
                    if c == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    // ---- structure -----------------------------------------------------

    fn parse_alternation(&mut self) -> Result<Node> {
        let start = self.pos;
        let mut branches = vec![self.parse_concat()?];
        while self.eat_structural('|') {
            branches.push(self.parse_concat()?);
        }
        if branches.len() == 1 {
            if let Some(only) = branches.pop() {
                return Ok(only);
            }
        }
        Ok(self.node(Token::Alternation(branches), start))
    }

    fn parse_concat(&mut self) -> Result<Node> {
        let start = self.pos;
        let mut items: Vec<Node> = Vec::new();
        loop {
            self.skip_trivia();
            if self.peek().is_none() || self.at_structural('|') || self.at_structural(')') {
                break;
            }
            if self.emacs {
                // Emacs: * + ? are literal at the start of a branch or right after ^.
                let after_caret = items.len() == 1 && matches!(&items[0].token, Token::Assertion(a) if a == "^");
                if items.is_empty() || after_caret {
                    if let Some(c @ ('*' | '+' | '?')) = self.peek() {
                        let start = self.pos;
                        self.pos += 1;
                        items.push(self.node(Token::Literal(c), start));
                        continue;
                    }
                }
                let at_start = items.is_empty();
                items.push(self.emacs_quantified(at_start)?);
                continue;
            }
            items.push(self.parse_quantified()?);
        }
        match items.len() {
            0 => Ok(self.node(Token::Empty, start)),
            1 => Ok(items.pop().unwrap_or_else(|| self.node(Token::Empty, start))),
            _ => Ok(self.node(Token::Concat(items), start)),
        }
    }

    fn parse_quantified(&mut self) -> Result<Node> {
        let start = self.pos;
        let atom = self.parse_atom()?;
        if self.posix {
            // `a+?` is (a+)? in POSIX: each quantifier repeats what came before.
            let mut node = atom;
            while let Some((min, max)) = self.parse_quantifier_bounds()? {
                node = self.node(Token::Quantifier { min, max, greedy: true, possessive: false, inner: Box::new(node) }, start);
            }
            return Ok(node);
        }
        self.skip_trivia();
        let Some((min, max)) = self.parse_quantifier_bounds()? else {
            return Ok(atom);
        };
        let mut greedy = true;
        let mut possessive = false;
        if self.eat('?') {
            greedy = false;
        } else if self.peek() == Some('+') {
            let plus = self.pos;
            self.pos += 1;
            possessive = true;
            self.feature(Feature::PossessiveQuantifier, plus);
        }
        Ok(self.node(Token::Quantifier { min, max, greedy, possessive, inner: Box::new(atom) }, start))
    }

    fn parse_quantifier_bounds(&mut self) -> Result<Option<(u32, Option<u32>)>> {
        let bounds = match self.peek() {
            Some('*') => Some((0, None, 1)),
            Some('+') => Some((1, None, 1)),
            Some('?') => Some((0, Some(1), 1)),
            Some('{') => match self.try_braces(self.pos)? {
                None if self.posix => return self.error("invalid repetition count in {…}", self.pos),
                bounds => bounds,
            },
            _ => None,
        };
        let Some((min, max, len)) = bounds else {
            return Ok(None);
        };
        if let Some(max) = max {
            if min > max {
                return self.error("quantifier range is out of order", self.pos);
            }
        }
        if self.posix && max.unwrap_or(min).max(min) > POSIX_DUP_MAX {
            return self.error(format!("POSIX allows at most {POSIX_DUP_MAX} repetitions"), self.pos);
        }
        self.pos += len;
        Ok(Some((min, max)))
    }

    /// Reads `{n}`, `{n,}` or `{n,m}` at `at` without consuming it.
    /// Returns `(min, max, length)`, or `None` when the brace is a literal.
    fn try_braces(&self, at: usize) -> Result<Option<(u32, Option<u32>, usize)>> {
        let mut i = at + 1;
        let read_number = |i: &mut usize| -> Result<Option<u32>> {
            let begin = *i;
            let mut value: u32 = 0;
            while let Some(d) = self.chars.get(*i).and_then(|c| c.to_digit(10)) {
                value = match value.checked_mul(10).and_then(|v| v.checked_add(d)) {
                    Some(v) => v,
                    None => return self.error("repetition count is too large", at),
                };
                *i += 1;
            }
            Ok(if *i > begin { Some(value) } else { None })
        };
        let Some(min) = read_number(&mut i)? else {
            return Ok(None);
        };
        match self.chars.get(i) {
            Some('}') => Ok(Some((min, Some(min), i + 1 - at))),
            Some(',') => {
                i += 1;
                let max = read_number(&mut i)?;
                if self.chars.get(i) == Some(&'}') {
                    Ok(Some((min, max, i + 1 - at)))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    fn parse_atom(&mut self) -> Result<Node> {
        let start = self.pos;
        let Some(c) = self.peek() else {
            return self.error("unexpected end of pattern", start);
        };
        match c {
            '(' => self.parse_group(),
            '[' => self.parse_class(),
            '\\' => self.parse_escape(),
            '.' => {
                self.pos += 1;
                Ok(self.node(Token::Dot, start))
            }
            '^' | '$' => {
                self.pos += 1;
                Ok(self.node(Token::Assertion(c.to_string()), start))
            }
            '*' | '+' | '?' => self.error("quantifier has nothing to repeat", start),
            '{' if self.posix || self.try_braces(start)?.is_some() => self.error("quantifier has nothing to repeat", start),
            _ => {
                self.pos += 1;
                Ok(self.node(Token::Literal(c), start))
            }
        }
    }

    // ---- groups --------------------------------------------------------

    fn parse_group(&mut self) -> Result<Node> {
        let start = self.pos;
        self.pos += 1; // '('
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.error(format!("groups are nested deeper than {MAX_DEPTH}"), start);
        }
        let result = self.parse_group_body(start);
        self.depth -= 1;
        result
    }

    fn close_group(&mut self, start: usize) -> Result<Box<Node>> {
        let inner = self.parse_alternation()?;
        if !self.eat_structural(')') {
            return self.error("missing closing parenthesis for group", start);
        }
        Ok(Box::new(inner))
    }

    fn capture(&mut self, start: usize, name: Option<String>, feature: Option<Feature>) -> Result<Node> {
        self.groups += 1;
        let index = self.groups;
        let inner = self.close_group(start)?;
        if let Some(feature) = feature {
            self.feature(feature, start);
        }
        Ok(self.node(Token::CaptureGroup { index, name, inner }, start))
    }

    fn parse_group_body(&mut self, start: usize) -> Result<Node> {
        if self.posix || !self.eat('?') {
            return self.capture(start, None, None);
        }
        let Some(kind) = self.peek() else {
            return self.error("unterminated group", start);
        };
        match kind {
            ':' => {
                self.pos += 1;
                let inner = self.close_group(start)?;
                Ok(self.node(Token::Group { flags: None, inner }, start))
            }
            '=' | '!' => {
                self.pos += 1;
                self.lookaround(start, true, kind == '!')
            }
            '<' if matches!(self.peek_at(1), Some('=') | Some('!')) => {
                let negated = self.peek_at(1) == Some('!');
                self.pos += 2;
                self.lookaround(start, false, negated)
            }
            '<' => {
                self.pos += 1;
                let name = self.read_name('>')?;
                self.capture(start, Some(name), Some(Feature::NamedGroupAngle))
            }
            '\'' => {
                self.pos += 1;
                let name = self.read_name('\'')?;
                self.capture(start, Some(name), Some(Feature::NamedGroupQuote))
            }
            'P' => match self.peek_at(1) {
                Some('<') => {
                    self.pos += 2;
                    let name = self.read_name('>')?;
                    self.capture(start, Some(name), Some(Feature::NamedGroupPython))
                }
                Some('=') => {
                    self.pos += 2;
                    let name = self.read_name(')')?;
                    self.feature(Feature::PythonNamedBackreference, start);
                    Ok(self.node(Token::Backreference { index: None, name: Some(name) }, start))
                }
                Some('>') => {
                    self.pos += 2;
                    let name = self.read_name(')')?;
                    self.feature(Feature::Recursion, start);
                    Ok(self.node(Token::Recursion(name), start))
                }
                _ => self.error("unknown group syntax after (?P", start),
            },
            '>' => {
                self.pos += 1;
                let inner = self.close_group(start)?;
                self.feature(Feature::AtomicGroup, start);
                Ok(self.node(Token::AtomicGroup(inner), start))
            }
            '#' => {
                self.pos += 1;
                let text_start = self.pos;
                while self.peek().is_some_and(|c| c != ')') {
                    self.pos += 1;
                }
                if !self.eat(')') {
                    return self.error("unterminated comment group", start);
                }
                let text = self.text(text_start, self.pos - 1);
                self.feature(Feature::CommentGroup, start);
                Ok(self.node(Token::Comment(text), start))
            }
            '(' => self.conditional(start),
            'R' => self.recursion(start),
            '0'..='9' => self.recursion(start),
            '+' | '-' if self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) => self.recursion(start),
            c if c.is_ascii_alphabetic() || c == '-' => self.flags(start),
            other => self.error(format!("unknown group syntax (?{other}"), start),
        }
    }

    fn lookaround(&mut self, start: usize, ahead: bool, negated: bool) -> Result<Node> {
        let inner = self.close_group(start)?;
        self.feature(if ahead { Feature::Lookahead } else { Feature::Lookbehind }, start);
        Ok(self.node(Token::Lookaround { ahead, negated, inner }, start))
    }

    fn recursion(&mut self, start: usize) -> Result<Node> {
        let text_start = self.pos;
        while self.peek().is_some_and(|c| c != ')') {
            self.pos += 1;
        }
        let target = self.text(text_start, self.pos);
        if !self.eat(')') {
            return self.error("unterminated recursion group", start);
        }
        let digits = target.strip_prefix(['+', '-']).unwrap_or(&target);
        let valid = target == "R" || (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()));
        if !valid {
            return self.error(format!("invalid recursion target (?{target})"), start);
        }
        self.feature(Feature::Recursion, start);
        Ok(self.node(Token::Recursion(target), start))
    }

    fn flags(&mut self, start: usize) -> Result<Node> {
        let flag_start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic() || c == '-') {
            self.pos += 1;
        }
        let flags = self.text(flag_start, self.pos);
        let turns_on_x = flags.split('-').next().is_some_and(|on| on.contains('x'));
        let turns_off_x = flags.split('-').nth(1).is_some_and(|off| off.contains('x'));
        if self.eat(')') {
            // Applies to the rest of the pattern (an approximation of "rest of the enclosing group").
            if turns_on_x {
                self.extended = true;
            }
            if turns_off_x {
                self.extended = false;
            }
            self.feature(Feature::InlineFlags, start);
            return Ok(self.node(Token::InlineFlags(flags), start));
        }
        if self.eat(':') {
            let outer = self.extended;
            if turns_on_x {
                self.extended = true;
            }
            if turns_off_x {
                self.extended = false;
            }
            let inner = self.close_group(start);
            self.extended = outer;
            let inner = inner?;
            self.feature(Feature::ScopedFlags, start);
            return Ok(self.node(Token::Group { flags: Some(flags), inner }, start));
        }
        self.error(format!("unknown inline flag group (?{flags}"), start)
    }

    fn conditional(&mut self, start: usize) -> Result<Node> {
        let condition_start = self.pos;
        let mut assertion_node = None;
        let condition = if self.peek_at(1) == Some('?') {
            // Assertion condition, e.g. (?(?=a)b|c)
            let assertion = self.parse_group()?;
            match assertion.token {
                Token::Lookaround { .. } => {
                    assertion_node = Some(Box::new(assertion));
                    self.feature(Feature::AssertionConditional, start);
                    "assertion".to_string()
                }
                _ => return self.error("a conditional's assertion must be a lookaround", condition_start),
            }
        } else {
            self.pos += 1; // '('
            let text_start = self.pos;
            while self.peek().is_some_and(|c| c != ')') {
                self.pos += 1;
            }
            if self.peek() != Some(')') {
                return self.error("unterminated condition", condition_start);
            }
            let text = self.text(text_start, self.pos);
            self.pos += 1;
            if text.is_empty() {
                return self.error("empty condition", condition_start);
            }
            text
        };
        let yes = self.parse_concat()?;
        let no = if self.eat('|') { Some(Box::new(self.parse_concat()?)) } else { None };
        if self.peek() == Some('|') {
            return self.error("conditional group has more than two branches", start);
        }
        if !self.eat(')') {
            return self.error("missing closing parenthesis for group", start);
        }
        self.feature(Feature::Conditional, start);
        Ok(self.node(Token::Conditional { condition, assertion: assertion_node, yes: Box::new(yes), no }, start))
    }

    /// Reads a group name up to and including `terminator`.
    fn read_name(&mut self, terminator: char) -> Result<String> {
        let name_start = self.pos;
        while self.peek().is_some_and(|c| c != terminator) {
            self.pos += 1;
        }
        if self.peek() != Some(terminator) {
            return self.error("unterminated group name", name_start);
        }
        let name = self.text(name_start, self.pos);
        self.pos += 1;
        let mut chars = name.chars();
        let valid_start = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_');
        if !valid_start || !chars.all(|c| c.is_alphanumeric() || c == '_') {
            return self.error(format!("invalid group name '{name}'"), name_start);
        }
        Ok(name)
    }

    // ---- character classes ----------------------------------------------

    fn parse_class(&mut self) -> Result<Node> {
        if self.posix {
            return self.parse_posix_bracket();
        }
        let start = self.pos;
        self.pos += 1; // '['
        let negated = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(c) = self.peek() else {
                return self.error("missing closing ] for character class", start);
            };
            if c == ']' && !first {
                self.pos += 1;
                break;
            }
            first = false;
            if c == '[' && self.peek_at(1) == Some(':') {
                if let Some(end) = self.find_posix_end() {
                    let item_start = self.pos;
                    self.pos = end;
                    items.push(self.text(item_start, end));
                    self.feature(Feature::PosixClass, item_start);
                    continue;
                }
            }
            let item_start = self.pos;
            let (text, value) = self.class_atom()?;
            if self.peek() == Some('-') && self.peek_at(1).is_some_and(|n| n != ']') {
                self.pos += 1; // '-'
                let (text_to, value_to) = self.class_atom()?;
                if let (Some(from), Some(to)) = (value, value_to) {
                    if from > to {
                        return self.error("character class range is out of order", item_start);
                    }
                }
                items.push(format!("{text}-{text_to}"));
            } else {
                items.push(text);
            }
        }
        let token = if negated { Token::NegatedClass(items) } else { Token::Class(items) };
        Ok(self.node(token, start))
    }

    /// A POSIX bracket expression: `]` first is literal, a backslash is literal,
    /// `[:name:]` is a class. Members are stored Perl-escaped (`escape_class_char`).
    fn parse_posix_bracket(&mut self) -> Result<Node> {
        let start = self.pos;
        self.pos += 1; // '['
        let negated = self.eat('^');
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(c) = self.peek() else {
                return self.error("missing closing ] for bracket expression", start);
            };
            if c == ']' && !first {
                self.pos += 1;
                break;
            }
            first = false;
            if c == '[' && matches!(self.peek_at(1), Some('.' | '=')) {
                return self.error("collating elements such as [.x.] and [=x=] are not supported", self.pos);
            }
            if c == '[' && self.peek_at(1) == Some(':') {
                let Some(end) = self.find_posix_end() else {
                    return self.error("unterminated character class name", self.pos);
                };
                let item_start = self.pos;
                self.pos = end;
                items.push(self.text(item_start, end));
                self.feature(Feature::PosixClass, item_start);
                continue;
            }
            let item_start = self.pos;
            self.pos += 1;
            let to = self.peek_at(1);
            if self.peek() == Some('-') && to.is_some_and(|n| n != ']') {
                self.pos += 2;
                let to = to.unwrap_or(c);
                if c > to {
                    return self.error("character class range is out of order", item_start);
                }
                items.push(format!("{}-{}", escape_class_char(c), escape_class_char(to)));
            } else {
                items.push(escape_class_char(c));
            }
        }
        let token = if negated { Token::NegatedClass(items) } else { Token::Class(items) };
        Ok(self.node(token, start))
    }

    /// End index (exclusive) of a `[:name:]` starting at `pos`, if it is one.
    fn find_posix_end(&self) -> Option<usize> {
        let mut i = self.pos + 2;
        while let Some(&c) = self.chars.get(i) {
            if c == ':' && self.chars.get(i + 1) == Some(&']') {
                return Some(i + 2);
            }
            if !c.is_ascii_alphabetic() && c != '^' {
                return None;
            }
            i += 1;
        }
        None
    }

    /// One class member: its text as written, and its character value when it has one.
    fn class_atom(&mut self) -> Result<(String, Option<char>)> {
        let start = self.pos;
        let Some(c) = self.peek() else {
            return self.error("missing closing ] for character class", start);
        };
        self.pos += 1;
        if c != '\\' {
            return Ok((c.to_string(), Some(c)));
        }
        let Some(k) = self.peek() else {
            return self.error("pattern ends with a lone backslash", start);
        };
        self.pos += 1;
        match k {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => Ok((format!("\\{k}"), None)),
            'h' | 'H' | 'v' | 'V' => {
                let feature = if k.eq_ignore_ascii_case(&'h') { Feature::HorizontalSpace } else { Feature::VerticalSpace };
                self.feature(feature, start);
                Ok((format!("\\{k}"), None))
            }
            'p' | 'P' => {
                let text = self.read_property(k, start)?;
                self.feature(Feature::UnicodeProperty, start);
                Ok((text, None))
            }
            'b' => Ok(("\\b".to_string(), Some('\u{8}'))),
            _ => {
                let value = self.char_escape(k, start)?.unwrap_or(k);
                Ok((self.text(start, self.pos), Some(value)))
            }
        }
    }

    // ---- escapes -------------------------------------------------------

    fn parse_escape(&mut self) -> Result<Node> {
        let start = self.pos;
        self.pos += 1; // '\'
        let Some(k) = self.peek() else {
            return self.error("pattern ends with a lone backslash", start);
        };
        self.pos += 1;
        if self.posix {
            return self.posix_escape(k, start);
        }
        let assertion = |p: &mut Self, feature: Option<Feature>| {
            if let Some(f) = feature {
                p.feature(f, start);
            }
            Ok(p.node(Token::Assertion(format!("\\{k}")), start))
        };
        match k {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' | 'h' | 'H' | 'v' | 'V' | 'R' => {
                match k {
                    'h' | 'H' => self.feature(Feature::HorizontalSpace, start),
                    'v' | 'V' => self.feature(Feature::VerticalSpace, start),
                    'R' => self.feature(Feature::Linebreak, start),
                    _ => {}
                }
                Ok(self.node(Token::Class(vec![format!("\\{k}")]), start))
            }
            'b' | 'B' => assertion(self, None),
            'A' => assertion(self, Some(Feature::StartOfText)),
            'z' => assertion(self, Some(Feature::EndOfText)),
            'Z' => assertion(self, Some(Feature::EndOfTextBeforeNewline)),
            'G' => assertion(self, Some(Feature::ContinueAnchor)),
            'K' => {
                self.feature(Feature::KeepOut, start);
                Ok(self.node(Token::KeepOut, start))
            }
            'p' | 'P' => {
                let text = self.read_property(k, start)?;
                self.feature(Feature::UnicodeProperty, start);
                Ok(self.node(Token::Class(vec![text]), start))
            }
            '1'..='9' => {
                let mut index = k.to_digit(10).unwrap_or(0);
                while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
                    index = match index.checked_mul(10).and_then(|v| v.checked_add(d)) {
                        Some(v) => v,
                        None => return self.error("backreference number is too large", start),
                    };
                    self.pos += 1;
                }
                self.feature(Feature::Backreference, start);
                Ok(self.node(Token::Backreference { index: Some(index), name: None }, start))
            }
            'k' => {
                let close = match self.peek() {
                    Some('<') => '>',
                    Some('\'') => '\'',
                    Some('{') => '}',
                    _ => return self.error("\\k must be followed by <name>", start),
                };
                self.pos += 1;
                // Ruby's relative form \k<-1> / \k<+1>.
                if matches!(self.peek(), Some('-' | '+')) && self.peek_at(1).is_some_and(|c| c.is_ascii_digit()) {
                    let text_start = self.pos;
                    self.pos += 1;
                    while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                        self.pos += 1;
                    }
                    let text = self.text(text_start, self.pos);
                    if !self.eat(close) {
                        return self.error("unterminated relative backreference", start);
                    }
                    self.feature(Feature::RubyRelativeBackreference, start);
                    return Ok(self.node(Token::Backreference { index: None, name: Some(text) }, start));
                }
                let name = self.read_name(close)?;
                self.feature(Feature::NamedBackreference, start);
                Ok(self.node(Token::Backreference { index: None, name: Some(name) }, start))
            }
            'g' => self.g_reference(start),
            'Q' => self.quote_meta(start),
            'E' => Ok(self.node(Token::Empty, start)),
            _ => {
                if let Some(value) = self.char_escape(k, start)? {
                    return Ok(self.node(Token::Literal(value), start));
                }
                if k.is_ascii_alphanumeric() {
                    return self.error(format!("unknown escape \\{k}"), start);
                }
                Ok(self.node(Token::Literal(k), start))
            }
        }
    }

    /// Escapes in POSIX ERE, as musl reads them. Only `\` before a special
    /// character is portable; the rest are musl's extensions (shared with GNU):
    /// \d \w \s and their negations, \< \> word anchors, \n \t \r \f \e, and
    /// \1–\9, which musl accepts but never matches in ERE. Any other letter is
    /// itself.
    fn posix_escape(&mut self, k: char, start: usize) -> Result<Node> {
        match k {
            'd' | 'D' | 'w' | 'W' | 's' | 'S' => Ok(self.node(Token::Class(vec![format!("\\{k}")]), start)),
            'b' | 'B' | '<' | '>' => Ok(self.node(Token::Assertion(format!("\\{k}")), start)),
            '1'..='9' => {
                self.feature(Feature::Backreference, start);
                Ok(self.node(Token::Backreference { index: k.to_digit(10), name: None }, start))
            }
            'n' => Ok(self.node(Token::Literal('\n'), start)),
            'r' => Ok(self.node(Token::Literal('\r'), start)),
            't' => Ok(self.node(Token::Literal('\t'), start)),
            'f' => Ok(self.node(Token::Literal('\u{C}'), start)),
            'e' => Ok(self.node(Token::Literal('\u{1B}'), start)),
            _ => Ok(self.node(Token::Literal(k), start)),
        }
    }

    // ---- Emacs dialect ----------------------------------------------------

    /// An Emacs atom and its quantifiers: * + ? (each lazy with a trailing ?),
    /// and \{n,m\}, which a following quantifier repeats again.
    fn emacs_quantified(&mut self, at_start: bool) -> Result<Node> {
        let start = self.pos;
        let mut node = self.emacs_atom(at_start)?;
        // A * + ? right after ^ is a literal character, not a quantifier.
        if matches!(&node.token, Token::Assertion(a) if a == "^") {
            return Ok(node);
        }
        loop {
            let bounds = match self.peek() {
                Some('*') => Some((0, None, 1)),
                Some('+') => Some((1, None, 1)),
                Some('?') => Some((0, Some(1), 1)),
                Some('\\') if self.peek_at(1) == Some('{') => Some(self.emacs_interval()?),
                _ => None,
            };
            let Some((min, max, len)) = bounds else { break };
            let interval = len > 1;
            self.pos += len;
            let greedy = interval || !self.eat('?');
            node = self.node(Token::Quantifier { min, max, greedy, possessive: false, inner: Box::new(node) }, start);
        }
        Ok(node)
    }

    /// Reads \{n\}, \{n,\}, \{,m\} or \{n,m\} at `pos` without consuming it.
    fn emacs_interval(&self) -> Result<(u32, Option<u32>, usize)> {
        let at = self.pos;
        let mut i = at + 2;
        let number = |i: &mut usize| -> Option<u32> {
            let begin = *i;
            while self.chars.get(*i).is_some_and(|c| c.is_ascii_digit()) {
                *i += 1;
            }
            self.text(begin, *i).parse().ok()
        };
        let min = number(&mut i);
        let (min, max) = if self.chars.get(i) == Some(&',') {
            i += 1;
            (min.unwrap_or(0), number(&mut i))
        } else {
            match min {
                Some(n) => (n, Some(n)),
                None => return self.error("invalid content of \\{\\}", at),
            }
        };
        if self.chars.get(i) != Some(&'\\') || self.chars.get(i + 1) != Some(&'}') {
            return self.error("unmatched \\{", at);
        }
        if max.is_some_and(|m| m < min) {
            return self.error("invalid content of \\{\\}", at);
        }
        Ok((min, max, i + 2 - at))
    }

    fn emacs_atom(&mut self, at_start: bool) -> Result<Node> {
        let start = self.pos;
        let Some(c) = self.peek() else {
            return self.error("unexpected end of pattern", start);
        };
        // $ is special only where a branch ends: at the end, or before \) or \|.
        let next = self.pos + 1;
        let dollar_ends = next == self.chars.len()
            || (self.chars.get(next) == Some(&'\\') && matches!(self.chars.get(next + 1), Some(')' | '|')));
        match c {
            '[' => self.parse_posix_bracket(),
            '.' => {
                self.pos += 1;
                Ok(self.node(Token::Dot, start))
            }
            // ^ is special only where a branch starts.
            '^' if at_start => {
                self.pos += 1;
                Ok(self.node(Token::Assertion("^".to_string()), start))
            }
            '$' if dollar_ends => {
                self.pos += 1;
                Ok(self.node(Token::Assertion("$".to_string()), start))
            }
            '\\' => {
                let Some(k) = self.peek_at(1) else {
                    return self.error("trailing backslash", start);
                };
                if k == '(' {
                    return self.emacs_group();
                }
                self.pos += 2;
                self.emacs_escape(k, start)
            }
            _ => {
                self.pos += 1;
                Ok(self.node(Token::Literal(c), start))
            }
        }
    }

    /// \( … \), \(?: … \) (shy) and \(?N: … \) (explicitly numbered).
    fn emacs_group(&mut self) -> Result<Node> {
        let start = self.pos;
        self.pos += 2; // \(
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.error(format!("groups are nested deeper than {MAX_DEPTH}"), start);
        }
        let result = self.emacs_group_body(start);
        self.depth -= 1;
        result
    }

    fn emacs_group_body(&mut self, start: usize) -> Result<Node> {
        if self.peek() != Some('?') {
            return self.capture(start, None, None);
        }
        let digits_start = self.pos + 1;
        let mut i = digits_start;
        while self.chars.get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        if self.chars.get(i) != Some(&':') {
            return self.error("invalid \\(? group", start);
        }
        self.pos = i + 1;
        if i == digits_start {
            let inner = self.close_group(start)?;
            return Ok(self.node(Token::Group { flags: None, inner }, start));
        }
        let index: u32 = self.text(digits_start, i).parse().unwrap_or(0);
        self.explicit_numbering = true;
        self.groups = self.groups.max(index);
        let inner = self.close_group(start)?;
        Ok(self.node(Token::CaptureGroup { index, name: None, inner }, start))
    }

    fn emacs_escape(&mut self, k: char, start: usize) -> Result<Node> {
        let specific = |p: &mut Self, len: usize| {
            p.pos += len;
            let text = p.text(start, p.pos);
            Ok(p.node(Token::FlavorSpecific(text), start))
        };
        match k {
            'w' | 'W' => Ok(self.node(Token::Class(vec![format!("\\{k}")]), start)),
            's' | 'S' => match self.peek() {
                // Whitespace syntax is written \s- or "\s " (and \sw is word syntax).
                Some('-' | ' ') => {
                    self.pos += 1;
                    Ok(self.node(Token::Class(vec![format!("\\{k}")]), start))
                }
                Some('w') => {
                    self.pos += 1;
                    Ok(self.node(Token::Class(vec![format!("\\{}", if k == 's' { 'w' } else { 'W' })]), start))
                }
                Some(_) => specific(self, 1),
                None => self.error("premature end of regular expression", start),
            },
            'c' | 'C' => match self.peek() {
                Some(_) => specific(self, 1),
                None => self.error("premature end of regular expression", start),
            },
            '`' => {
                self.feature(Feature::StartOfText, start);
                Ok(self.node(Token::Assertion("\\A".to_string()), start))
            }
            '\'' => {
                self.feature(Feature::EndOfText, start);
                Ok(self.node(Token::Assertion("\\z".to_string()), start))
            }
            '=' => specific(self, 0),
            'b' | 'B' | '<' | '>' => Ok(self.node(Token::Assertion(format!("\\{k}")), start)),
            '_' if matches!(self.peek(), Some('<' | '>')) => specific(self, 1),
            '1'..='9' => {
                self.feature(Feature::Backreference, start);
                Ok(self.node(Token::Backreference { index: k.to_digit(10), name: None }, start))
            }
            '{' => self.error("nothing to repeat before \\{", start),
            _ => Ok(self.node(Token::Literal(k), start)),
        }
    }

    /// `\g1`, `\g{1}`, `\g{-1}`, `\g{name}` are backreferences;
    /// `\g<name>` and `\g'name'` are subroutine calls.
    fn g_reference(&mut self, start: usize) -> Result<Node> {
        match self.peek() {
            Some('{') => {
                self.pos += 1;
                let text_start = self.pos;
                while self.peek().is_some_and(|c| c != '}') {
                    self.pos += 1;
                }
                if !self.eat('}') {
                    return self.error("unterminated \\g{…} reference", start);
                }
                let text = self.text(text_start, self.pos - 1);
                if text.is_empty() {
                    return self.error("empty \\g{} reference", start);
                }
                let index = text.parse::<u32>().ok();
                let unsigned = text.trim_start_matches(['-', '+']);
                let numeric = !unsigned.is_empty() && unsigned.chars().all(|c| c.is_ascii_digit());
                let feature = match (numeric, unsigned.len() != text.len()) {
                    (true, true) => Feature::RelativeBackreference,
                    (true, false) => Feature::Backreference,
                    (false, _) => Feature::NamedBackreference,
                };
                self.feature(feature, start);
                let name = if index.is_some() { None } else { Some(text) };
                Ok(self.node(Token::Backreference { index, name }, start))
            }
            Some(open @ ('<' | '\'')) => {
                let close = if open == '<' { '>' } else { '\'' };
                self.pos += 1;
                let text_start = self.pos;
                while self.peek().is_some_and(|c| c != close) {
                    self.pos += 1;
                }
                if !self.eat(close) {
                    return self.error("unterminated \\g subroutine call", start);
                }
                let target = self.text(text_start, self.pos - 1);
                self.feature(Feature::OnigurumaSubroutine, start);
                Ok(self.node(Token::Recursion(target), start))
            }
            Some(c) if c.is_ascii_digit() => {
                let digits_start = self.pos;
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
                let index = self.text(digits_start, self.pos).parse::<u32>().ok();
                if index.is_none() {
                    return self.error("backreference number is too large", start);
                }
                self.feature(Feature::Backreference, start);
                Ok(self.node(Token::Backreference { index, name: None }, start))
            }
            _ => self.error("invalid \\g reference", start),
        }
    }

    /// `\Q…\E`: everything up to `\E` (or the end) is literal.
    fn quote_meta(&mut self, start: usize) -> Result<Node> {
        let mut literals = Vec::new();
        while self.pos < self.chars.len() {
            if self.peek() == Some('\\') && self.peek_at(1) == Some('E') {
                self.pos += 2;
                break;
            }
            let at = self.pos;
            let c = self.chars.get(at).copied().unwrap_or_default();
            self.pos += 1;
            literals.push(Node { token: Token::Literal(c), span: [self.offset(at), self.offset(at + 1)] });
        }
        self.feature(Feature::QuoteMeta, start);
        Ok(self.node(if literals.is_empty() { Token::Empty } else { Token::Concat(literals) }, start))
    }

    fn read_property(&mut self, k: char, start: usize) -> Result<String> {
        if self.eat('{') {
            let name_start = self.pos;
            while self.peek().is_some_and(|c| c != '}') {
                self.pos += 1;
            }
            if !self.eat('}') {
                return self.error("unterminated \\p{…} property", start);
            }
            if self.pos - 1 == name_start {
                return self.error("empty \\p{} property", start);
            }
            return Ok(self.text(start, self.pos));
        }
        match self.peek() {
            Some(c) if c.is_ascii_alphabetic() => {
                self.pos += 1;
                Ok(self.text(start, self.pos))
            }
            _ => self.error(format!("\\{k} must be followed by a property name"), start),
        }
    }

    /// Character escapes shared by classes and the main pattern. `pos` is just
    /// past the escape letter `k`. Returns `None` when `k` is not one of them.
    fn char_escape(&mut self, k: char, start: usize) -> Result<Option<char>> {
        let simple = match k {
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            'f' => Some('\u{C}'),
            'e' => Some('\u{1B}'),
            'a' => Some('\u{7}'),
            _ => None,
        };
        if simple.is_some() {
            return Ok(simple);
        }
        match k {
            'x' => {
                let code = if self.eat('{') { self.hex_until_brace(start)? } else { self.hex_digits(1, 2, start)? };
                self.code_point(code, start).map(Some)
            }
            'u' => {
                let code = if self.eat('{') { self.hex_until_brace(start)? } else { self.hex_digits(4, 4, start)? };
                self.code_point(code, start).map(Some)
            }
            '0' => {
                let mut code = 0u32;
                for _ in 0..2 {
                    match self.peek().and_then(|c| c.to_digit(8)) {
                        Some(d) => {
                            code = code * 8 + d;
                            self.pos += 1;
                        }
                        None => break,
                    }
                }
                self.code_point(code, start).map(Some)
            }
            'c' => match self.peek() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pos += 1;
                    self.code_point(c.to_ascii_uppercase() as u32 % 32, start).map(Some)
                }
                _ => self.error("\\c must be followed by a letter", start),
            },
            _ => Ok(None),
        }
    }

    fn hex_digits(&mut self, min: usize, max: usize, start: usize) -> Result<u32> {
        let mut code = 0u32;
        let mut count = 0;
        while count < max {
            match self.peek().and_then(|c| c.to_digit(16)) {
                Some(d) => {
                    code = code * 16 + d;
                    self.pos += 1;
                    count += 1;
                }
                None => break,
            }
        }
        if count < min {
            return self.error("invalid hexadecimal escape", start);
        }
        Ok(code)
    }

    fn hex_until_brace(&mut self, start: usize) -> Result<u32> {
        let mut code = 0u32;
        let mut count = 0;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(16)) {
            code = match code.checked_mul(16).and_then(|v| v.checked_add(d)) {
                Some(v) => v,
                None => return self.error("code point is too large", start),
            };
            self.pos += 1;
            count += 1;
        }
        if count == 0 || !self.eat('}') {
            return self.error("invalid hexadecimal escape", start);
        }
        Ok(code)
    }

    fn code_point(&self, code: u32, start: usize) -> Result<char> {
        match char::from_u32(code) {
            Some(c) => Ok(c),
            None => self.error(format!("\\u{{{code:X}}} is not a valid code point"), start),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    fn ok(p: &str) -> Parsed {
        parse(p, false).unwrap_or_else(|e| panic!("{p}: {e:?}"))
    }

    fn uses(p: &str) -> Vec<Feature> {
        ok(p).features.into_iter().map(|(f, _)| f).collect()
    }

    #[test]
    fn spec_shapes_serialize_as_documented() {
        let ast = to_value(ok("a").ast).unwrap();
        assert_eq!(ast, json!({ "type": "Literal", "value": "a", "span": [0, 1] }));

        let ast = to_value(ok("(?<y>a+)").ast).unwrap();
        assert_eq!(ast["type"], "CaptureGroup");
        assert_eq!(ast["value"]["index"], 1);
        assert_eq!(ast["value"]["name"], "y");
        let q = &ast["value"]["inner"];
        assert_eq!(q["type"], "Quantifier");
        assert_eq!(q["value"]["min"], 1);
        assert_eq!(q["value"]["max"], serde_json::Value::Null);
        assert_eq!(q["value"]["greedy"], true);
    }

    #[test]
    fn parses_constructs_the_old_rust_only_parser_rejected() {
        assert_eq!(uses("(?<=a)b"), [Feature::Lookbehind]);
        assert_eq!(uses("(a)\\1"), [Feature::Backreference]);
        assert_eq!(uses("a++"), [Feature::PossessiveQuantifier]);
        assert_eq!(uses("a\\Kb"), [Feature::KeepOut]);
        assert_eq!(uses("(a)?(?(1)b|c)"), [Feature::Conditional]);
    }

    #[test]
    fn recognises_every_named_group_and_backreference_form() {
        assert_eq!(uses("(?<n>a)\\k<n>"), [Feature::NamedGroupAngle, Feature::NamedBackreference]);
        assert_eq!(uses("(?P<n>a)(?P=n)"), [Feature::NamedGroupPython, Feature::PythonNamedBackreference]);
        assert_eq!(uses("(?'n'a)\\k'n'"), [Feature::NamedGroupQuote, Feature::NamedBackreference]);
        assert_eq!(uses("(a)\\g{1}\\g<1>"), [Feature::Backreference, Feature::OnigurumaSubroutine]);
        assert_eq!(uses("(a)\\g{-1}"), [Feature::RelativeBackreference]);
        assert_eq!(uses("(a)\\k<-1>"), [Feature::RubyRelativeBackreference]);
        assert_eq!(uses("(?(?=a)ab|cd)"), [Feature::Lookahead, Feature::AssertionConditional, Feature::Conditional]);
        assert_eq!(uses("\\h\\v\\R[\\h]"), [Feature::HorizontalSpace, Feature::VerticalSpace, Feature::Linebreak, Feature::HorizontalSpace]);
    }

    #[test]
    fn groups_are_numbered_in_opening_order() {
        let ast = to_value(ok("(a(?<x>b))(c)").ast).unwrap();
        let items = &ast["value"];
        assert_eq!(items[0]["value"]["index"], 1);
        assert_eq!(items[0]["value"]["inner"]["value"][1]["value"]["index"], 2);
        assert_eq!(items[1]["value"]["index"], 3);
        assert_eq!(ok("(a(?<x>b))(c)").groups, 3);
    }

    #[test]
    fn spans_are_utf16_offsets() {
        // The emoji takes two UTF-16 units, so the lookbehind starts at 2.
        let parsed = ok("😀(?<=a)");
        assert_eq!(parsed.features[0], (Feature::Lookbehind, [2, 8]));
    }

    #[test]
    fn extended_mode_skips_whitespace_and_comments() {
        let ast = to_value(parse("a b # note\n c", true).unwrap().ast).unwrap();
        assert_eq!(ast["type"], "Concat");
        assert_eq!(ast["value"].as_array().unwrap().len(), 3);
        // Turned on inline, it applies to what follows.
        assert_eq!(to_value(ok("(?x) a b").ast).unwrap()["value"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn classes_keep_members_as_written() {
        let ast = to_value(ok("[^a-z\\d[:alpha:]]").ast).unwrap();
        assert_eq!(ast, json!({ "type": "NegatedClass", "value": ["a-z", "\\d", "[:alpha:]"], "span": [0, 17] }));
        let ast = to_value(ok("[]a]").ast).unwrap();
        assert_eq!(ast["value"], json!(["]", "a"]));
    }

    #[test]
    fn literal_braces_are_not_quantifiers() {
        assert_eq!(to_value(ok("a{").ast).unwrap()["type"], "Concat");
        assert_eq!(to_value(ok("a{2,3}?").ast).unwrap()["value"]["greedy"], false);
    }

    #[test]
    fn errors_point_at_the_problem() {
        let cases = [
            ("(ab", 0, "missing closing parenthesis"),
            ("ab)", 2, "unmatched closing parenthesis"),
            ("[ab", 0, "missing closing ]"),
            ("*a", 0, "nothing to repeat"),
            ("a{3,2}", 1, "out of order"),
            ("[z-a]", 1, "out of order"),
            ("(?<1x>a)", 3, "invalid group name"),
            ("a\\", 1, "lone backslash"),
            ("\\q", 0, "unknown escape"),
            ("😀(", 2, "missing closing parenthesis"),
        ];
        for (pattern, index, message) in cases {
            let err = parse(pattern, false).expect_err(pattern);
            assert_eq!(err.index, index, "{pattern}: {err:?}");
            assert!(err.message.contains(message), "{pattern}: {err:?}");
        }
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_stack_overflow() {
        let deep = "(".repeat(MAX_DEPTH + 1) + &")".repeat(MAX_DEPTH + 1);
        assert!(parse(&deep, false).unwrap_err().message.contains("nested deeper"));
        let fine = "(".repeat(MAX_DEPTH) + &")".repeat(MAX_DEPTH);
        assert!(parse(&fine, false).is_ok());
    }

    fn posix(p: &str) -> serde_json::Value {
        to_value(parse_for(p, "posix", false).unwrap_or_else(|e| panic!("{p}: {e:?}")).ast).unwrap()
    }

    #[test]
    fn posix_brackets_keep_backslashes_literal() {
        assert_eq!(posix("[\\d]"), json!({ "type": "Class", "value": ["\\\\", "d"], "span": [0, 4] }));
        assert_eq!(posix("[]a-]")["value"], json!(["\\]", "a", "\\-"]));
        assert_eq!(posix("[^]a]")["type"], "NegatedClass");
        assert_eq!(posix("[[:alpha:]_]")["value"], json!(["[:alpha:]", "_"]));
        assert_eq!(posix(r"[\n-z]")["value"], json!([r"\\", "n-z"]));
    }

    #[test]
    fn posix_groups_always_capture_and_quantifiers_stack() {
        assert_eq!(posix("(a)")["type"], "CaptureGroup");
        assert!(parse_for("(?:a)", "posix", false).unwrap_err().message.contains("nothing to repeat"));
        let q = posix("a+?");
        assert_eq!(q["value"]["min"], 0);
        assert_eq!(q["value"]["inner"]["value"]["min"], 1);
        assert_eq!(q["value"]["greedy"], true);
    }

    #[test]
    fn posix_limits_and_escapes() {
        assert!(parse_for("a{256}", "posix", false).unwrap_err().message.contains("255"));
        assert!(parse_for("a{", "posix", false).is_err());
        assert!(parse_for("[[.a.]]", "posix", false).unwrap_err().message.contains("collating"));
        assert_eq!(posix("\\."), json!({ "type": "Literal", "value": ".", "span": [0, 2] }));
        assert_eq!(posix("\\q")["value"], "q");
        assert_eq!(posix("\\<")["type"], "Assertion");
        // (?…) is never special, so a pattern written for Perl does not parse as POSIX.
        assert!(parse_for("a(?=b)", "posix", false).is_err());
    }

    fn emacs(p: &str) -> serde_json::Value {
        to_value(parse_for(p, "emacs", false).unwrap_or_else(|e| panic!("{p}: {e:?}")).ast).unwrap()
    }

    #[test]
    fn emacs_groups_alternation_and_intervals_are_backslashed() {
        let ast = emacs(r"\(a\|b\)\{2,3\}(x|y){z}");
        assert_eq!(ast["value"][0]["type"], "Quantifier");
        assert_eq!(ast["value"][0]["value"]["min"], 2);
        assert_eq!(ast["value"][0]["value"]["inner"]["type"], "CaptureGroup");
        assert_eq!(ast["value"][1], json!({ "type": "Literal", "value": "(", "span": [15, 16] }));
        assert_eq!(emacs(r"\(?:a\)")["type"], "Group");
        assert!(parse_for(r"\(?2:a\)", "emacs", false).unwrap().explicit_numbering);
    }

    #[test]
    fn emacs_anchors_and_stars_depend_on_context() {
        assert_eq!(emacs("^a")["value"][0]["type"], "Assertion");
        assert_eq!(emacs("a^b")["value"][1]["type"], "Literal");
        assert_eq!(emacs("*a")["value"][0]["type"], "Literal");
        assert_eq!(emacs("^*")["value"][1]["type"], "Literal");
        assert_eq!(emacs("a$")["value"][1]["type"], "Assertion");
        assert_eq!(emacs("a$b")["value"][1]["type"], "Literal");
        assert_eq!(emacs(r"\(a$\)")["value"]["inner"]["value"][1]["type"], "Assertion");
        // Lazy only after * + ?; after \{n\} a ? is another quantifier.
        assert_eq!(emacs("a+?")["value"]["greedy"], false);
        assert_eq!(emacs(r"a\{2\}?")["value"]["min"], 0);
    }

    #[test]
    fn emacs_escapes() {
        assert_eq!(emacs(r"\n")["value"], "n");
        assert_eq!(emacs(r"\`a\'")["value"][0]["value"], "\\A");
        assert_eq!(emacs(r"\s-")["value"], json!(["\\s"]));
        assert_eq!(emacs(r"\s_")["type"], "FlavorSpecific");
        assert_eq!(emacs(r"\_<")["type"], "FlavorSpecific");
        assert_eq!(emacs(r"[a\]")["value"], json!(["a", "\\\\"]));
        // \10 is \1 followed by 0.
        assert_eq!(emacs(r"\(a\)\10")["value"][2]["value"], "0");
    }

    #[test]
    fn never_panics_on_hostile_input() {
        let samples = [
            "", "(", ")", "[", "]", "\\", "(?", "(?<", "(?P", "(?(", "(?(1)", "(?(?=", "\\k", "\\k<",
            "\\g", "\\g{", "\\p", "\\p{", "\\x{", "\\x{110000}", "\\u", "\\c", "a{99999999999}",
            "a{1,99999999999}", "[[:", "[[:alpha", "\\Q", "(?#", "(?R", "(?-", "(?x", "(?x:", "\u{0}",
            "😀😀(", "[\\", "[a-", "[a-\\", "(?<=", "(?>", "a**", "(?i",
        ];
        for sample in samples {
            let _ = parse(sample, false);
            let _ = parse(sample, true);
            let _ = parse_for(sample, "posix", false);
            let _ = parse_for(sample, "emacs", false);
        }
    }
}
