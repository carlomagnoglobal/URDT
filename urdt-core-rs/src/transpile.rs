//! Cross-flavor transpiler: rewrites syntax that differs between engines.
//!
//! Only rewrites with a well-defined meaning are performed. Anything that
//! cannot be expressed in the target flavor returns `Err` instead of guessing.

/// Flavors the engine knows about.
pub const FLAVORS: &[&str] = &["javascript", "pcre2", "perl", "python", ".NET", "java", "ruby", "go", "rust"];

pub fn check_flavor(flavor: &str) -> Result<(), String> {
    if FLAVORS.contains(&flavor) {
        Ok(())
    } else {
        Err(format!("unknown flavor '{flavor}'; expected one of {FLAVORS:?}"))
    }
}

/// Rewrite `pattern` from one flavor's syntax to another's.
///
/// Handled today:
/// - Named groups: Python `(?P<name>…)` <-> `(?<name>…)` (JS, PCRE2, .NET).
/// - Named backreferences: Python `(?P=name)` <-> `\k<name>`.
/// - Unsupported in JavaScript: conditional groups `(?(…)…)` and atomic groups `(?>…)`.
pub fn transpile_pattern(pattern: &str, from: &str, to: &str) -> Result<String, String> {
    check_flavor(from)?;
    check_flavor(to)?;
    if from == to {
        return Ok(pattern.to_string());
    }

    let to_python = to == "python";
    let from_python = from == "python";
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::with_capacity(pattern.len() + 8);
    let mut in_class = false;
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == '\\' {
            // `\k<name>` -> `(?P=name)` when targeting Python.
            if !in_class && to_python && chars.get(i + 1) == Some(&'k') && chars.get(i + 2) == Some(&'<') {
                if let Some((name, next)) = read_until(&chars, i + 3, '>') {
                    out.push_str(&format!("(?P={name})"));
                    i = next;
                    continue;
                }
            }
            out.push(c);
            if let Some(&escaped) = chars.get(i + 1) {
                out.push(escaped);
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if in_class {
            if c == ']' {
                in_class = false;
            }
            out.push(c);
            i += 1;
            continue;
        }

        match c {
            '[' => {
                in_class = true;
                out.push(c);
                i += 1;
                // A leading `^` and a leading `]` are literal class members.
                if chars.get(i) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
                if chars.get(i) == Some(&']') {
                    out.push(']');
                    i += 1;
                }
            }
            '(' if chars.get(i + 1) == Some(&'?') => {
                // Python `(?P<name>` -> `(?<name>` for other flavors.
                if from_python && starts_with(&chars, i, "(?P<") {
                    out.push_str("(?<");
                    i += 4;
                    continue;
                }
                // `(?<name>` -> `(?P<name>` for Python; skip lookbehinds `(?<=` / `(?<!`.
                if to_python && starts_with(&chars, i, "(?<") {
                    let after = chars.get(i + 3).copied();
                    if after != Some('=') && after != Some('!') {
                        out.push_str("(?P<");
                        i += 3;
                        continue;
                    }
                }
                // Python `(?P=name)` -> `\k<name>` for other flavors.
                if from_python && starts_with(&chars, i, "(?P=") {
                    if let Some((name, next)) = read_until(&chars, i + 4, ')') {
                        out.push_str(&format!("\\k<{name}>"));
                        i = next;
                        continue;
                    }
                }
                if to == "javascript" && (starts_with(&chars, i, "(?(") || starts_with(&chars, i, "(?>")) {
                    return Err(format!(
                        "construct at position {i} is not supported by javascript (conditional or atomic group)"
                    ));
                }
                out.push(c);
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }

    Ok(out)
}

fn starts_with(chars: &[char], at: usize, prefix: &str) -> bool {
    prefix.chars().enumerate().all(|(k, p)| chars.get(at + k) == Some(&p))
}

/// Read characters from `start` up to `terminator`. Returns the collected
/// text and the index just past the terminator, or `None` if unterminated.
fn read_until(chars: &[char], start: usize, terminator: char) -> Option<(String, usize)> {
    let mut name = String::new();
    let mut j = start;
    while let Some(&ch) = chars.get(j) {
        if ch == terminator {
            return if name.is_empty() { None } else { Some((name, j + 1)) };
        }
        name.push(ch);
        j += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_named_group_to_javascript() {
        assert_eq!(transpile_pattern("(?P<y>\\d+)", "python", "javascript").unwrap(), "(?<y>\\d+)");
    }

    #[test]
    fn javascript_named_group_to_python() {
        assert_eq!(transpile_pattern("(?<y>\\d+)", "javascript", "python").unwrap(), "(?P<y>\\d+)");
    }

    #[test]
    fn named_backreference_round_trip() {
        assert_eq!(transpile_pattern("(?P<w>a)(?P=w)", "python", "javascript").unwrap(), "(?<w>a)\\k<w>");
        assert_eq!(transpile_pattern("(?<w>a)\\k<w>", "javascript", "python").unwrap(), "(?P<w>a)(?P=w)");
    }

    #[test]
    fn lookbehind_is_not_treated_as_named_group() {
        assert_eq!(transpile_pattern("(?<=a)b", "javascript", "python").unwrap(), "(?<=a)b");
    }

    #[test]
    fn class_contents_are_left_alone() {
        assert_eq!(transpile_pattern("[(?P<x>)]", "python", "javascript").unwrap(), "[(?P<x>)]");
    }

    #[test]
    fn unsupported_target_is_an_error() {
        assert!(transpile_pattern("(?>a)", "pcre2", "javascript").is_err());
        assert!(transpile_pattern("a", "cobol", "javascript").is_err());
    }
}
