//! Reading a number out of a JSON or CSV results file.

use std::path::Path;

use serde_json::Value;

/// Largest results file paperlock reads.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub fn load(path: &Path) -> Result<Value, String> {
    let meta = std::fs::metadata(path).map_err(|_| format!("{} does not exist", path.display()))?;
    if meta.len() > MAX_BYTES {
        return Err(format!("{} is larger than 64 MB", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("json") => serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} is not valid JSON: {e}", path.display())),
        Some("csv") => {
            parse_csv(&bytes).map_err(|e| format!("{} is not valid CSV: {e}", path.display()))
        }
        _ => Err(format!(
            "{}: only .json and .csv results are supported",
            path.display()
        )),
    }
}

/// A CSV file becomes an array of objects, one per data row, keyed by the header.
pub fn parse_csv(bytes: &[u8]) -> Result<Value, String> {
    let mut rdr = csv::ReaderBuilder::new().flexible(false).from_reader(bytes);
    let headers = rdr.headers().map_err(|e| e.to_string())?.clone();
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|e| e.to_string())?;
        let obj = headers
            .iter()
            .zip(rec.iter())
            .map(|(h, v)| (h.to_string(), Value::String(v.to_string())))
            .collect();
        rows.push(Value::Object(obj));
    }
    Ok(Value::Array(rows))
}

/// Follows a dotted path: object keys and array indexes, for example `runs.2.acc`.
pub fn lookup<'a>(root: &'a Value, path: &str) -> Result<&'a Value, String> {
    let mut cur = root;
    for seg in path.split('.') {
        cur = match cur {
            Value::Object(m) => m
                .get(seg)
                .ok_or_else(|| format!("no key {seg:?} in {path:?}"))?,
            Value::Array(a) => {
                let i: usize = seg
                    .parse()
                    .map_err(|_| format!("{seg:?} in {path:?} is not an index"))?;
                a.get(i)
                    .ok_or_else(|| format!("index {i} is out of range in {path:?}"))?
            }
            _ => return Err(format!("{path:?} goes past a plain value at {seg:?}")),
        };
    }
    Ok(cur)
}

/// The values of a column: a path to an array, then a key read from every element,
/// for example `acc` on a CSV file or `runs.acc` in JSON.
pub fn column(root: &Value, path: &str) -> Result<Vec<Value>, String> {
    let segs: Vec<&str> = path.split('.').collect();
    let mut cur = root;
    for (n, seg) in segs.iter().enumerate() {
        match cur {
            Value::Array(a) if seg.parse::<usize>().is_err() => {
                let rest = segs[n..].join(".");
                return a.iter().map(|e| lookup(e, &rest).cloned()).collect();
            }
            _ => cur = lookup(cur, seg)?,
        }
    }
    match cur {
        Value::Array(a) => Ok(a.clone()),
        _ => Err(format!("{path:?} is not a column of values")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dotted_paths() {
        let v = json!({"test": {"acc": 0.5}, "runs": [{"loss": 1.0}]});
        assert_eq!(lookup(&v, "test.acc").unwrap(), &json!(0.5));
        assert_eq!(lookup(&v, "runs.0.loss").unwrap(), &json!(1.0));
        assert!(lookup(&v, "runs.1.loss").is_err());
        assert!(lookup(&v, "test.acc.x").is_err());
    }

    #[test]
    fn columns() {
        let v = parse_csv(b"seed,acc\n1,0.9\n2,0.8\n").unwrap();
        assert_eq!(column(&v, "acc").unwrap(), vec![json!("0.9"), json!("0.8")]);
        let j = json!({"runs": [{"acc": 1}, {"acc": 2}], "list": [3, 4]});
        assert_eq!(column(&j, "runs.acc").unwrap(), vec![json!(1), json!(2)]);
        assert_eq!(column(&j, "list").unwrap(), vec![json!(3), json!(4)]);
        assert!(column(&j, "runs.nope").is_err());
    }

    #[test]
    fn csv_rows() {
        let v = parse_csv(b"model,acc\na,0.9\nb,0.8\n").unwrap();
        assert_eq!(lookup(&v, "1.acc").unwrap(), &json!("0.8"));
    }
}
