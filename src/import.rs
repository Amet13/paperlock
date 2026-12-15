//! Reading run exports from Weights & Biases and `MLflow` into one results file.
//!
//! The input is a file the tool exported earlier, so nothing here touches the network. The
//! output is JSON that `paperlock.toml` can bind to, for example `runs.0.metrics.accuracy`:
//!
//! ```json
//! { "source": "mlflow", "runs": [ { "id": "...", "name": "...", "metrics": {}, "params": {} } ] }
//! ```

use serde_json::{Map, Value, json};

use crate::source;

fn num(s: &str) -> Value {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .and_then(serde_json::Number::from_f64)
        .map_or_else(|| Value::String(s.to_string()), Value::Number)
}

fn run(id: &str, name: &str, metrics: &Map<String, Value>, params: &Map<String, Value>) -> Value {
    json!({ "id": id, "name": name, "metrics": metrics, "params": params })
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// An `MLflow` `search_runs` CSV: `run_id`, `metrics.<name>`, `params.<name>`.
fn mlflow_csv(rows: &[Value]) -> Value {
    let runs = rows
        .iter()
        .filter_map(Value::as_object)
        .map(|row| {
            let mut metrics = Map::new();
            let mut params = Map::new();
            for (k, v) in row {
                let s = v.as_str().unwrap_or_default();
                if s.is_empty() {
                    continue;
                }
                if let Some(name) = k.strip_prefix("metrics.") {
                    metrics.insert(name.to_string(), num(s));
                } else if let Some(name) = k.strip_prefix("params.") {
                    params.insert(name.to_string(), num(s));
                }
            }
            let name = text(row.get("tags.mlflow.runName"));
            run(&text(row.get("run_id")), &name, &metrics, &params)
        })
        .collect::<Vec<_>>();
    json!({ "source": "mlflow", "runs": runs })
}

/// A Weights & Biases CSV export: `Name`/`ID` columns, every other numeric column is a metric.
fn wandb_csv(rows: &[Value]) -> Value {
    let runs = rows
        .iter()
        .filter_map(Value::as_object)
        .map(|row| {
            let mut metrics = Map::new();
            let mut params = Map::new();
            for (k, v) in row {
                let s = v.as_str().unwrap_or_default();
                if s.is_empty() || ["Name", "ID", "State"].contains(&k.as_str()) {
                    continue;
                }
                let n = num(s);
                if n.is_number() {
                    metrics.insert(k.clone(), n);
                } else {
                    params.insert(k.clone(), n);
                }
            }
            run(
                &text(row.get("ID")),
                &text(row.get("Name")),
                &metrics,
                &params,
            )
        })
        .collect::<Vec<_>>();
    json!({ "source": "wandb", "runs": runs })
}

fn from_pairs(list: Option<&Value>) -> Map<String, Value> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|kv| {
            Some((
                kv.get("key")?.as_str()?.to_string(),
                kv.get("value")?.clone(),
            ))
        })
        .collect()
}

/// The `MLflow` REST `runs/search` or `runs/get` JSON.
fn mlflow_json(v: &Value) -> Option<Value> {
    let list: Vec<&Value> = match v.get("runs").and_then(Value::as_array) {
        Some(a) => a.iter().collect(),
        None => vec![v.get("run")?],
    };
    let runs = list
        .into_iter()
        .map(|r| {
            let info = r.get("info");
            let data = r.get("data");
            run(
                &text(info.and_then(|i| i.get("run_id").or_else(|| i.get("run_uuid")))),
                &text(info.and_then(|i| i.get("run_name"))),
                &from_pairs(data.and_then(|d| d.get("metrics"))),
                &from_pairs(data.and_then(|d| d.get("params"))),
            )
        })
        .collect::<Vec<_>>();
    Some(json!({ "source": "mlflow", "runs": runs }))
}

/// A W&B API run (`summary`, `config`), a list of them, or a bare `wandb-summary.json`.
fn wandb_json(v: &Value) -> Value {
    let one = |r: &Value| -> Value {
        let (summary, config) = match (r.get("summary"), r.get("config")) {
            (None, None) => (r.as_object().cloned().unwrap_or_default(), Map::new()),
            (s, c) => (
                s.and_then(Value::as_object).cloned().unwrap_or_default(),
                c.and_then(Value::as_object).cloned().unwrap_or_default(),
            ),
        };
        // Internal keys such as `_runtime` and `_wandb` are not results.
        let metrics = summary
            .into_iter()
            .filter(|(k, _)| !k.starts_with('_'))
            .collect();
        run(&text(r.get("id")), &text(r.get("name")), &metrics, &config)
    };
    let runs = match v {
        Value::Array(a) => a.iter().map(one).collect(),
        other => vec![one(other)],
    };
    json!({ "source": "wandb", "runs": runs })
}

/// Normalizes an export. `ext` is the file extension, `json` or `csv`.
pub fn import(bytes: &[u8], ext: &str) -> Result<Value, String> {
    match ext.to_ascii_lowercase().as_str() {
        "csv" => {
            let rows = source::parse_csv(bytes).map_err(|e| format!("not valid CSV: {e}"))?;
            let rows = rows.as_array().cloned().unwrap_or_default();
            let first = rows.first().and_then(Value::as_object);
            let Some(first) = first else {
                return Err("the CSV has no data rows".into());
            };
            if first.contains_key("run_id") || first.keys().any(|k| k.starts_with("metrics.")) {
                Ok(mlflow_csv(&rows))
            } else if first.contains_key("Name") || first.contains_key("ID") {
                Ok(wandb_csv(&rows))
            } else {
                Err("unrecognized CSV: expected an MLflow export (run_id, metrics.*) or a Weights & Biases export (Name, ID)".into())
            }
        }
        "json" => {
            let v: Value =
                serde_json::from_slice(bytes).map_err(|e| format!("not valid JSON: {e}"))?;
            Ok(mlflow_json(&v).unwrap_or_else(|| wandb_json(&v)))
        }
        _ => Err("only .json and .csv exports are supported".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mlflow_csv_columns() {
        let v = import(
            b"run_id,metrics.acc,params.lr,tags.mlflow.runName\nr1,0.91,0.001,base\n",
            "csv",
        )
        .unwrap();
        assert_eq!(v["source"], "mlflow");
        assert_eq!(v["runs"][0]["id"], "r1");
        assert_eq!(v["runs"][0]["name"], "base");
        assert_eq!(v["runs"][0]["metrics"]["acc"], 0.91);
        assert_eq!(v["runs"][0]["params"]["lr"], 0.001);
    }

    #[test]
    fn mlflow_rest_json() {
        let src = br#"{"runs":[{"info":{"run_id":"r2"},"data":{"metrics":[{"key":"acc","value":0.5}],"params":[{"key":"lr","value":"0.1"}]}}]}"#;
        let v = import(src, "json").unwrap();
        assert_eq!(v["runs"][0]["metrics"]["acc"], 0.5);
        assert_eq!(v["runs"][0]["params"]["lr"], "0.1");
    }

    #[test]
    fn wandb_summary_file_drops_internal_keys() {
        let v = import(br#"{"acc": 0.8, "_runtime": 12, "_wandb": {}}"#, "json").unwrap();
        assert_eq!(v["source"], "wandb");
        assert_eq!(v["runs"][0]["metrics"]["acc"], 0.8);
        assert!(v["runs"][0]["metrics"].get("_runtime").is_none());
    }

    #[test]
    fn wandb_api_run_and_csv() {
        let v = import(
            br#"[{"id":"a","name":"x","summary":{"loss":0.2},"config":{"lr":0.1}}]"#,
            "json",
        )
        .unwrap();
        assert_eq!(v["runs"][0]["id"], "a");
        assert_eq!(v["runs"][0]["params"]["lr"], 0.1);
        let c = import(
            b"Name,ID,State,loss,optimizer\nx,a,finished,0.2,adam\n",
            "csv",
        )
        .unwrap();
        assert_eq!(c["runs"][0]["metrics"]["loss"], 0.2);
        assert_eq!(c["runs"][0]["params"]["optimizer"], "adam");
    }

    #[test]
    fn unknown_csv_is_refused() {
        assert!(import(b"a,b\n1,2\n", "csv").is_err());
    }
}
