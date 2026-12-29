//! `stale-best`: a bold table cell that is no longer the best of its column.
//!
//! In each `tabular`, the cells of one column that hold a single `\pl` mark are compared.
//! The direction (higher or lower is better) is read from the numbers written in the paper:
//! a bold cell that was the column's max (or min) there is expected to still be so in the results.

use std::ops::Range;

use crate::scan::Mark;

#[derive(Debug)]
pub struct Stale {
    pub mark: usize,
    pub message: String,
}

struct Cell {
    mark: usize,
    col: usize,
    bold: bool,
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn number(s: &str) -> Option<f64> {
    let t: String = s
        .replace("\\%", "")
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '$' && *c != '%')
        .collect();
    t.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Byte ranges of the bodies of `tabular` and `tabularx` environments.
fn bodies(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for env in ["tabular", "tabularx"] {
        let begin = format!("\\begin{{{env}}}");
        let end = format!("\\end{{{env}}}");
        let mut from = 0;
        while let Some(p) = text[from..].find(&begin) {
            let start = from + p + begin.len();
            let Some(q) = text[start..].find(&end) else {
                break;
            };
            out.push(start..start + q);
            from = start + q + end.len();
        }
    }
    out
}

/// Positions of `&` and `\\` outside comments; `(is_row_break, byte)`.
fn delimiters(text: &str, body: &Range<usize>) -> Vec<(bool, usize)> {
    let mut out = Vec::new();
    let mut bytes = text.as_bytes()[body.clone()].iter().enumerate();
    while let Some((i, &c)) = bytes.next() {
        match c {
            b'%' => {
                bytes.find(|&(_, &c)| c == b'\n');
            }
            // `\\` breaks the row; any other escape (`\&`, `\%`) is skipped whole.
            b'\\' => {
                if matches!(bytes.next(), Some((_, b'\\'))) {
                    out.push((true, body.start + i));
                }
            }
            b'&' => out.push((false, body.start + i)),
            _ => {}
        }
    }
    out
}

/// Cells (a mark alone, optionally bold) of one table.
fn cells(text: &str, marks: &[Mark], body: &Range<usize>) -> Vec<Cell> {
    let delims = delimiters(text, body);
    let mut out = Vec::new();
    for (idx, m) in marks.iter().enumerate() {
        if !body.contains(&m.value_span.start) {
            continue;
        }
        let at = m.value_span.start;
        let mut col = 0;
        let (mut lo, mut hi) = (body.start, body.end);
        for &(is_row, pos) in &delims {
            if pos < at {
                if is_row {
                    col = 0;
                    lo = pos + 2;
                } else {
                    col += 1;
                    lo = pos + 1;
                }
            } else {
                hi = pos;
                break;
            }
        }
        let cell = &text[lo..hi.max(lo)];
        let marks_in = marks
            .iter()
            .filter(|o| lo <= o.value_span.start && o.value_span.start < hi)
            .count();
        let bold =
            cell.contains("\\textbf{") || cell.contains("\\mathbf{") || cell.contains("\\bfseries");
        // Whatever is left once the mark and bold wrappers are gone must be empty.
        let Some(open) = cell.find("\\pl{") else {
            continue;
        };
        let tail = text.get(m.value_span.end + 1..hi).unwrap_or("");
        let rest = format!("{}{tail}", &cell[..open]);
        let rest = rest
            .replace("\\textbf{", "")
            .replace("\\mathbf{", "")
            .replace("\\bfseries", "")
            .replace("\\hline", "")
            .replace(['$', '}', '{'], "");
        let rest: String = rest
            .lines()
            .map(|l| l.split('%').next().unwrap_or(""))
            .collect();
        if marks_in == 1 && rest.trim().is_empty() {
            out.push(Cell {
                mark: idx,
                col,
                bold,
            });
        }
    }
    out
}

/// `value(key)` is the number the results give for a bound key, if there is one.
pub fn stale_best(
    text: &str,
    marks: &[Mark],
    mut value: impl FnMut(&str) -> Option<f64>,
) -> Vec<Stale> {
    let mut out = Vec::new();
    for body in bodies(text) {
        let cells = cells(text, marks, &body);
        let max_col = cells.iter().map(|c| c.col).max().unwrap_or(0);
        for col in 0..=max_col {
            let column: Vec<&Cell> = cells.iter().filter(|c| c.col == col).collect();
            let mut pairs = Vec::new();
            for c in &column {
                let (Some(w), Some(r)) = (number(&marks[c.mark].value), value(&marks[c.mark].key))
                else {
                    pairs.clear();
                    break;
                };
                pairs.push((c, w, r));
            }
            if pairs.len() < 2 {
                continue;
            }
            let ext = |f: fn(f64, f64) -> f64, k: fn(&(&&Cell, f64, f64)) -> f64| {
                pairs.iter().map(k).fold(f64::NAN, f)
            };
            let (wmax, wmin) = (ext(f64::max, |p| p.1), ext(f64::min, |p| p.1));
            let (rmax, rmin) = (ext(f64::max, |p| p.2), ext(f64::min, |p| p.2));
            for (c, w, r) in &pairs {
                if !c.bold || same(wmax, wmin) {
                    continue;
                }
                let (higher, lower) = (same(*w, wmax), same(*w, wmin));
                if higher == lower {
                    continue; // not the best in the paper either: not ours to judge
                }
                let ok = if higher {
                    same(*r, rmax)
                } else {
                    same(*r, rmin)
                };
                if !ok {
                    let m = &marks[c.mark];
                    out.push(Stale {
                        mark: c.mark,
                        message: format!(
                            "\\pl{{{}}} is bold as the {} of its column, but the results now have a {} one. Move the bold.",
                            m.key,
                            if higher { "highest" } else { "lowest" },
                            if higher { "higher" } else { "lower" },
                        ),
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::marks;

    fn run(tex: &str, vals: &[(&str, f64)]) -> Vec<String> {
        let m = marks(tex);
        stale_best(tex, &m, |k| vals.iter().find(|v| v.0 == k).map(|v| v.1))
            .into_iter()
            .map(|s| m[s.mark].key.clone())
            .collect()
    }

    const TABLE: &str = "\\begin{tabular}{lc}\nA & \\textbf{\\pl{a}{91.2}} \\\\\nB & \\pl{b}{88.0} \\\\\nC & \\pl{c}{80.0}\n\\end{tabular}\n";

    #[test]
    fn winner_flips() {
        assert_eq!(run(TABLE, &[("a", 0.85), ("b", 0.9), ("c", 0.8)]), ["a"]);
    }

    #[test]
    fn winner_stays() {
        assert_eq!(
            run(TABLE, &[("a", 0.95), ("b", 0.9), ("c", 0.8)]),
            [] as [&str; 0]
        );
    }

    #[test]
    fn lower_is_better_is_read_from_the_paper() {
        let t = TABLE.replace("91.2", "70.0");
        assert_eq!(run(&t, &[("a", 0.7), ("b", 0.6), ("c", 0.8)]), ["a"]);
        assert_eq!(
            run(&t, &[("a", 0.5), ("b", 0.6), ("c", 0.8)]),
            [] as [&str; 0]
        );
    }

    #[test]
    fn unbound_cells_are_not_judged() {
        assert_eq!(run(TABLE, &[("a", 0.85), ("b", 0.9)]), [] as [&str; 0]);
    }

    #[test]
    fn delimiters_skip_comments_and_escapes() {
        let t = "x & \\& \\% & % & \\\\\n\\\\ \\";
        let found: Vec<bool> = delimiters(t, &(0..t.len())).iter().map(|d| d.0).collect();
        assert_eq!(found, [false, false, true]);
    }
}
