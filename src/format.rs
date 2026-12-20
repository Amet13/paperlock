//! How a result is printed in the paper.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The value as the file has it.
    Raw,
    /// A whole number (rounded).
    Int,
    /// `fixed:N`: N decimals.
    Fixed(usize),
    /// `percent:N`: the value times 100, N decimals, no percent sign (write `\%` in the paper).
    Percent(usize),
}

impl Format {
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || {
            format!("Unknown format {s:?}. Use raw, int, fixed:N or percent:N (N from 0 to 12).")
        };
        let digits = |t: &str| t.parse::<usize>().ok().filter(|n| *n <= 12).ok_or_else(bad);
        match s {
            "raw" => Ok(Self::Raw),
            "int" => Ok(Self::Int),
            _ => match s.split_once(':') {
                Some(("fixed", n)) => Ok(Self::Fixed(digits(n)?)),
                Some(("percent", n)) => Ok(Self::Percent(digits(n)?)),
                _ => Err(bad()),
            },
        }
    }

    /// Prints `value`, or says why it cannot be printed in this format.
    pub fn render(self, value: &Value) -> Result<String, String> {
        if self == Self::Raw {
            return match value {
                Value::String(s) => Ok(s.clone()),
                Value::Number(n) => Ok(n.to_string()),
                Value::Bool(b) => Ok(b.to_string()),
                _ => Err("the value is not a number, string or boolean".into()),
            };
        }
        let x = number(value)?;
        if !x.is_finite() {
            return Err("the value is not a finite number".into());
        }
        Ok(match self {
            Self::Int => format!("{x:.0}"),
            Self::Fixed(n) => format!("{x:.n$}"),
            Self::Percent(n) => format!("{:.n$}", x * 100.0),
            Self::Raw => unreachable!(),
        })
    }
}

/// Prints `mean ± std` (sample standard deviation) of `values`, both in this format.
pub fn render_mean_std(format: Format, values: &[Value]) -> Result<String, String> {
    if values.len() < 2 {
        return Err("mean_std needs at least 2 values".into());
    }
    let xs = values.iter().map(number).collect::<Result<Vec<_>, _>>()?;
    #[allow(clippy::cast_precision_loss)]
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let part = |x: f64| format.render(&Value::from(x));
    Ok(format!("{} ± {}", part(mean)?, part(var.sqrt())?))
}

pub fn number(value: &Value) -> Result<f64, String> {
    match value {
        Value::Number(n) => n
            .as_f64()
            .ok_or_else(|| "the number is out of range".to_string()),
        Value::String(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("{s:?} is not a number")),
        _ => Err("the value is not a number".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn formats() {
        assert_eq!(Format::Percent(1).render(&json!(0.9123)).unwrap(), "91.2");
        assert_eq!(Format::Fixed(2).render(&json!("3.14159")).unwrap(), "3.14");
        assert_eq!(Format::Int.render(&json!(41.6)).unwrap(), "42");
        assert_eq!(Format::Raw.render(&json!("BERT")).unwrap(), "BERT");
        assert!(Format::Fixed(1).render(&json!("n/a")).is_err());
        assert!(Format::parse("percent:99").is_err());
        assert!(Format::parse("bogus").is_err());
    }

    #[test]
    fn mean_std() {
        let v = [json!(0.90), json!("0.92"), json!(0.94)];
        assert_eq!(
            render_mean_std(Format::Percent(1), &v).unwrap(),
            "92.0 ± 2.0"
        );
        assert!(render_mean_std(Format::Raw, &v[..1]).is_err());
        assert!(render_mean_std(Format::Raw, &[json!(1), json!("x")]).is_err());
    }
}
