//! SARIF 2.1.0 output, so findings appear as GitHub code-scanning annotations.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::check::{Finding, Severity};

const SCHEMA: &str = "https://json.schemastore.org/sarif-2.1.0.json";

fn level(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
    }
}

/// Builds the SARIF log for a list of findings.
pub fn log(findings: &[Finding]) -> Value {
    let mut rules: BTreeMap<&'static str, &Finding> = BTreeMap::new();
    for f in findings {
        rules.entry(f.rule.id()).or_insert(f);
    }
    let rules: Vec<Value> = rules
        .iter()
        .map(|(id, f)| {
            json!({
                "id": id,
                "helpUri": f.docs_url,
                "help": { "text": f.fix_hint },
                "shortDescription": { "text": f.fix_hint },
            })
        })
        .collect();
    let results: Vec<Value> = findings
        .iter()
        .map(|f| {
            json!({
                "ruleId": f.rule.id(),
                "level": level(f.severity),
                "message": { "text": f.message },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": {
                            "uri": f.file.to_string_lossy().replace('\\', "/"),
                        },
                        "region": { "startLine": f.line },
                    }
                }],
            })
        })
        .collect();
    json!({
        "$schema": SCHEMA,
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "paperlock",
                "informationUri": "https://github.com/Amet13/paperlock",
                "version": env!("CARGO_PKG_VERSION"),
                "rules": rules,
            }},
            "results": results,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Rule;
    use std::path::PathBuf;

    #[test]
    fn one_result_per_finding_with_its_line() {
        let f = Finding {
            tool: "paperlock",
            file: PathBuf::from("sections/a.tex"),
            line: 7,
            rule: Rule::StaleNumber,
            severity: Rule::StaleNumber.severity(),
            fix_hint: Rule::StaleNumber.fix_hint(),
            docs_url: Rule::StaleNumber.docs_url(),
            key: "acc".into(),
            found: "1".into(),
            expected: Some("2".into()),
            message: "stale".into(),
        };
        let v = log(&[f]);
        let r = &v["runs"][0]["results"][0];
        assert_eq!(r["ruleId"], "stale-number");
        assert_eq!(r["level"], "error");
        assert_eq!(
            r["locations"][0]["physicalLocation"]["region"]["startLine"],
            7
        );
        assert_eq!(
            v["runs"][0]["tool"]["driver"]["rules"][0]["id"],
            "stale-number"
        );
    }
}
