//! Finding `\pl{key}{value}` marks and `\input` lines in LaTeX source.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use pipeline_core::tex::{group, mask};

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

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// Start and end of every command `\name` whose name `want` accepts, in masked text.
fn commands<'a>(
    code: &'a str,
    want: impl Fn(&str) -> bool + 'a,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let mut from = 0;
    std::iter::from_fn(move || {
        while let Some(p) = code[from..].find('\\') {
            let at = from + p;
            let name = code[at + 1..]
                .find(|c: char| !c.is_ascii_alphabetic() && c != '@')
                .map_or(&code[at + 1..], |n| &code[at + 1..at + 1 + n]);
            if name.is_empty() {
                // `\\` and `\%` are two characters: the second one starts nothing.
                let second = code[at + 1..].chars().next().map_or(0, char::len_utf8);
                from = at + 1 + second;
                continue;
            }
            from = at + 1 + name.len();
            if want(name) {
                return Some((at, from));
            }
        }
        None
    })
}

/// The `{...}` group after `at`. Like TeX, spaces and one line break may come first.
fn argument(code: &str, at: usize) -> Option<Range<usize>> {
    let rest = &code[at..];
    let gap = rest.len() - rest.trim_start().len();
    if rest[..gap].matches('\n').count() > 1 {
        return None;
    }
    group(code, at + gap)
}

pub fn marks(text: &str) -> Vec<Mark> {
    let code = mask(text);
    commands(&code, |name| name == "pl")
        .filter_map(|(at, end)| {
            let key = argument(&code, end)?;
            let value = argument(&code, key.end + 1)?;
            // `\newcommand{\x}[1]{\pl{#1}{2}}` defines a mark; it is not one.
            if text[key.clone()].contains('#') {
                return None;
            }
            Some(Mark {
                key: text[key].trim().to_string(),
                value: text[value.clone()].to_string(),
                line: line_of(text, at),
                value_span: value,
            })
        })
        .collect()
}

/// A command that pulls in another `.tex` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Include {
    pub name: String,
    /// The folder argument of `\import{folder}{name}` and its relatives.
    pub dir: Option<String>,
    pub line: usize,
}

/// `\input{a}`, `\input a`, `\include{a}`, `\subfile{a}` and `\import{dir}{a}` outside comments.
pub fn includes(text: &str) -> Vec<Include> {
    const ONE: [&str; 4] = ["input", "include", "subfile", "subfileinclude"];
    const TWO: [&str; 6] = [
        "import",
        "subimport",
        "inputfrom",
        "subinputfrom",
        "includefrom",
        "subincludefrom",
    ];
    let code = mask(text);
    commands(&code, |name| ONE.contains(&name) || TWO.contains(&name))
        .filter_map(|(at, end)| {
            let arg = |r: Range<usize>| code[r].trim().trim_matches('"').to_string();
            let (dir, name) = if TWO.contains(&&code[at + 1..end]) {
                let end = end + usize::from(code[end..].starts_with('*'));
                let dir = argument(&code, end)?;
                let name = argument(&code, dir.end + 1)?;
                (Some(arg(dir)), arg(name))
            } else if let Some(name) = argument(&code, end) {
                (None, arg(name))
            } else {
                // The TeX form: `\input name`, up to a space.
                let rest = code[end..]
                    .strip_prefix([' ', '\t'])?
                    .trim_start_matches(' ');
                let stop = rest
                    .find(|c: char| c.is_whitespace() || matches!(c, '\\' | '{' | '}'))
                    .unwrap_or(rest.len());
                (None, rest[..stop].to_string())
            };
            // `#1` is a parameter in a macro definition, not a file.
            (!name.is_empty() && !name.contains('#')).then(|| Include {
                name,
                dir,
                line: line_of(text, at),
            })
        })
        .collect()
}

/// Finds an included file next to the main file (`root`) or next to the file that names it
/// (`here`). A path with `..` must stay inside `project`.
pub fn resolve_include(
    project: &Path,
    root: &Path,
    here: &Path,
    include: &Include,
) -> Option<PathBuf> {
    let mut rel = PathBuf::new();
    for part in Path::new(include.dir.as_deref().unwrap_or(""))
        .join(&include.name)
        .components()
    {
        match part {
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => return None,
            Component::ParentDir | Component::Normal(_) => rel.push(part),
        }
    }
    let climbs = rel.components().any(|c| c == Component::ParentDir);
    let mut with_tex = rel.clone().into_os_string();
    with_tex.push(".tex");
    [root, here]
        .into_iter()
        .flat_map(|dir| [dir.join(&rel), dir.join(&with_tex)])
        .find(|p| {
            p.is_file()
                && (!climbs
                    || matches!((p.canonicalize(), project.canonicalize()),
                        (Ok(p), Ok(project)) if p.starts_with(&project)))
        })
}

/// Files a TeX distribution ships and papers `\input`: they hold no results.
const SYSTEM_FILES: [&str; 5] = ["glyphtounicode", "binhex", "pdfcolorstack", "xy", "epsf"];

/// Whether an included file that was not found could hold marks. Generated files (`.bbl`,
/// `.pgf`) and files of the TeX distribution cannot.
pub fn may_hold_marks(include: &Include) -> bool {
    let path = Path::new(&include.name);
    let tex = path
        .extension()
        .is_none_or(|x| x.eq_ignore_ascii_case("tex") || x.to_string_lossy().contains(' '));
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    tex && !SYSTEM_FILES.contains(&stem.as_ref())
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
    fn macro_definitions_are_not_marks() {
        assert_eq!(marks("\\newcommand{\\x}[1]{\\pl{#1}{2}}").len(), 0);
        assert_eq!(
            marks("\\begin{verbatim}\n\\pl{a}{1}\n\\end{verbatim}").len(),
            0
        );
    }

    #[test]
    fn longer_command_names_are_not_marks() {
        assert_eq!(marks("\\place{a}{1} \\plot{a}{1}").len(), 0);
    }

    #[test]
    fn a_mark_may_have_spaces_and_a_line_break_between_its_parts() {
        let m = marks("x\n\\pl {a} {1}\n\\pl{b}%\n  {2}\n\\pl{c}\n\n{3} \\verb|x| \\pl{d}{4}");
        let got: Vec<_> = m.iter().map(|m| (m.key.as_str(), m.line)).collect();
        assert_eq!(got, [("a", 2), ("b", 3), ("d", 7)]);
    }

    fn names(text: &str) -> Vec<String> {
        includes(text)
            .into_iter()
            .map(|i| format!("{}{}", i.dir.unwrap_or_default(), i.name))
            .collect()
    }

    #[test]
    fn finds_includes() {
        assert_eq!(
            names("\\input{a}\n% \\input{b}\n\\include{sec/c}\n\\input d\n\\input e.tex\\relax"),
            ["a", "sec/c", "d", "e.tex"]
        );
        assert_eq!(
            names("\\subfile{s}\\import{p/}{f}\\subimport*{q/}{g}\\input{\"h\"}"),
            ["s", "p/f", "q/g", "h"]
        );
        assert_eq!(
            names("\\newcommand{\\x}[1]{\\input{#1}}\\includegraphics{y}").len(),
            0
        );
    }

    fn include(name: &str) -> Include {
        Include {
            name: name.into(),
            dir: None,
            line: 1,
        }
    }

    #[test]
    fn includes_cannot_leave_the_project() {
        let here = Path::new("src");
        let find =
            |project: &str, name| resolve_include(Path::new(project), here, here, &include(name));
        assert!(find("src", "../Cargo.toml").is_none());
        assert!(find(".", "../Cargo.toml").is_some());
        assert!(find(".", "/etc/passwd").is_none());
    }

    #[test]
    fn system_and_generated_files_hold_no_marks() {
        assert!(!may_hold_marks(&include("glyphtounicode.tex")));
        assert!(!may_hold_marks(&include("main.bbl")));
        assert!(may_hold_marks(&include("sec/results")));
    }
}
