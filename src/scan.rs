//! Finding `\pl{key}{value}` marks and `\input` lines in LaTeX source.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

/// One `\pl{key}{value}` in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub key: String,
    pub value: String,
    /// 1-based line of the `\pl`.
    pub line: usize,
    /// Byte range of `value` inside the file text.
    pub value_span: Range<usize>,
}

/// The part of `line` before an unescaped `%`.
fn code_part(line: &str) -> &str {
    let mut backslashes = 0;
    for (i, c) in line.char_indices() {
        match c {
            '\\' => backslashes += 1,
            '%' if backslashes % 2 == 0 => return &line[..i],
            _ => backslashes = 0,
        }
    }
    line
}

/// Reads a `{...}` group starting at `start` (which must be `{`); returns the inner byte range.
fn group(text: &str, start: usize) -> Option<Range<usize>> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(start + 1..i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn each_code_line(text: &str, mut f: impl FnMut(usize, usize, &str)) {
    let mut offset = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        f(n + 1, offset, code_part(line));
        offset += line.len();
    }
}

pub fn marks(text: &str) -> Vec<Mark> {
    let mut out = Vec::new();
    each_code_line(text, |line, offset, code| {
        let mut from = 0;
        while let Some(p) = code[from..].find("\\pl{") {
            let at = from + p;
            from = at + 4;
            let Some(key) = group(text, offset + at + 3) else {
                continue;
            };
            let Some(value) = group(text, key.end + 1) else {
                continue;
            };
            out.push(Mark {
                key: text[key].trim().to_string(),
                value: text[value.clone()].to_string(),
                line,
                value_span: value,
            });
        }
    });
    out
}

/// Names given to `\input{...}` and `\include{...}` outside comments.
pub fn includes(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    each_code_line(text, |_, offset, code| {
        for cmd in ["\\input{", "\\include{"] {
            let mut from = 0;
            while let Some(p) = code[from..].find(cmd) {
                let at = from + p;
                from = at + cmd.len();
                if let Some(g) = group(text, offset + at + cmd.len() - 1) {
                    out.push(text[g].trim().to_string());
                }
            }
        }
    });
    out
}

/// Resolves an `\input` name next to the main file. The result stays inside `root`.
pub fn resolve_include(root: &Path, name: &str) -> Option<PathBuf> {
    let rel = Path::new(name);
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return None;
    }
    let plain = root.join(rel);
    [plain.clone(), root.join(format!("{name}.tex"))]
        .into_iter()
        .find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_marks_outside_comments() {
        let t = "Accuracy is \\pl{acc}{91.2}\\% here.\n% \\pl{old}{1}\nloss \\pl{ loss }{0.{5}} \\% \\pl{x}{2}\n";
        let m = marks(t);
        assert_eq!(m.len(), 3);
        assert_eq!(
            (m[0].key.as_str(), m[0].value.as_str(), m[0].line),
            ("acc", "91.2", 1)
        );
        assert_eq!(
            (m[1].key.as_str(), m[1].value.as_str(), m[1].line),
            ("loss", "0.{5}", 3)
        );
        assert_eq!(m[2].key, "x");
        assert_eq!(&t[m[0].value_span.clone()], "91.2");
    }

    #[test]
    fn escaped_percent_is_not_a_comment() {
        assert_eq!(marks("50\\% \\pl{a}{1}").len(), 1);
        assert_eq!(marks("x \\\\% \\pl{a}{1}").len(), 0);
    }

    #[test]
    fn longer_command_names_are_not_marks() {
        assert_eq!(marks("\\place{a}{1} \\plot{a}{1}").len(), 0);
    }

    #[test]
    fn finds_includes() {
        assert_eq!(
            includes("\\input{a}\n% \\input{b}\n\\include{sec/c}"),
            ["a", "sec/c"]
        );
    }

    #[test]
    fn includes_cannot_leave_the_folder() {
        assert!(resolve_include(Path::new("."), "../secret").is_none());
        assert!(resolve_include(Path::new("."), "/etc/passwd").is_none());
    }
}
