//! Presentation only. Keep the original change ordinals for replay and expectations.
use gwt_core::{CompiledProgram, Type};
use num_bigint::BigInt;
use num_traits::{Signed, Zero};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Group {
    pub title: String,
    pub facts: Vec<String>,
    pub indices: Vec<usize>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Effect {
    Numeric(String, bool),
    Other(String),
}

type Effects = BTreeMap<Effect, Option<BigInt>>;

// GWT outputs are canonical, exponent-free numbers. Align their decimal points
// without converting through a host float, including differences over 512 digits.
const SCALE: usize = 512;
fn scaled(value: &Value) -> Option<BigInt> {
    let text = match value {
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        _ => return None,
    };
    let places = text.split_once('.').map_or(0, |(_, f)| f.len());
    let coefficient: BigInt = text.replace('.', "").parse().ok()?;
    Some(coefficient * BigInt::from(10).pow(SCALE.checked_sub(places)? as u32))
}

fn magnitude(n: &BigInt) -> String {
    let mut digits = format!("{:0width$}", n.abs(), width = SCALE + 1);
    digits.insert(digits.len() - SCALE, '.');
    digits
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn numeric_fields(program: &CompiledProgram, name: &str) -> BTreeSet<String> {
    fn collect(fields: &mut BTreeSet<String>, path: String, ty: &Type) {
        match ty {
            Type::Optional(inner) => collect(fields, path, inner),
            Type::Record(members) => {
                for (key, child) in members {
                    collect(fields, format!("{path}.{key}"), child);
                }
            }
            _ if ty.numeric() => {
                fields.insert(path);
            }
            _ => {}
        }
    }
    let mut fields = BTreeSet::new();
    if let Some(req) = program
        .inspect()
        .requests
        .into_iter()
        .find(|r| r.name == name)
    {
        for p in req.outputs {
            collect(&mut fields, p.name.to_owned(), p.ty);
        }
    }
    fields
}

fn field(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}

fn effects(path: &str, old: &Value, new: &Value, numeric: &BTreeSet<String>, out: &mut Effects) {
    if old == new {
        return;
    }
    if let (Some(a), Some(b)) = (old.as_object(), new.as_object()) {
        for (key, v) in a {
            let child = field(path, key);
            match b.get(key) {
                Some(w) => effects(&child, v, w, numeric, out),
                None => {
                    out.insert(Effect::Other(format!("{child} removed")), None);
                }
            }
        }
        for key in b.keys().filter(|k| !a.contains_key(*k)) {
            out.insert(Effect::Other(format!("{} added", field(path, key))), None);
        }
        return;
    }
    if numeric.contains(path) {
        if let (Some(a), Some(b)) = (scaled(old), scaled(new)) {
            let delta = b - a;
            if !delta.is_zero() {
                out.insert(
                    Effect::Numeric(path.to_owned(), delta.is_positive()),
                    Some(delta.abs()),
                );
                return;
            }
        }
    }
    let label = if old.is_array() || new.is_array() || old.is_object() || new.is_object() {
        format!("{path} changed")
    } else {
        format!("{path} {old} → {new}")
    };
    out.insert(Effect::Other(label), None);
}

fn describe(change: &Value, numeric: &BTreeSet<String>) -> Effects {
    let mut out = Effects::new();
    let a = &change["baseline"];
    let b = &change["candidate"];
    if a.get("rejection").is_some() {
        out.insert(
            Effect::Other("Previously rejected, now accepted".into()),
            None,
        );
    } else if b.get("rejection").is_some() {
        out.insert(
            Effect::Other("Previously accepted, now rejected".into()),
            None,
        );
    } else {
        effects("", &a["output"], &b["output"], numeric, &mut out);
    }
    out
}

// Each item property is existential on its own. Two such properties can come
// from different list elements, so never join them into one item predicate.
fn facts(
    path: &str,
    v: &Value,
    scalars: &mut BTreeMap<String, String>,
    items: &mut BTreeSet<String>,
) {
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                facts(&field(path, k), val, scalars, items);
            }
        }
        Value::Array(list) => {
            scalars.insert(format!("{path} length"), list.len().to_string());
            for item in list {
                if let Some(fields) = item.as_object() {
                    for (k, val) in fields {
                        if !val.is_object() && !val.is_array() {
                            items.insert(format!("{path} has an item with {k} = {val}"));
                        }
                    }
                }
            }
        }
        _ => {
            scalars.insert(path.to_string(), v.to_string());
        }
    }
}

fn observed(changes: &[Value], indices: &[usize]) -> Vec<String> {
    let mut values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut common = BTreeSet::new();
    for (n, i) in indices.iter().enumerate() {
        let mut fields = BTreeMap::new();
        let mut items = BTreeSet::new();
        facts("", &changes[*i]["witnesses"][0], &mut fields, &mut items);
        if n == 0 {
            common = items;
            for (key, val) in fields {
                values.insert(key, BTreeSet::from([val]));
            }
        } else {
            common.retain(|f| items.contains(f));
            values.retain(|key, set| {
                if let Some(v) = fields.get(key) {
                    set.insert(v.clone());
                    true
                } else {
                    false
                }
            });
        }
    }
    let mut result = Vec::new();
    for (key, set) in values {
        if set.len() == 1 {
            result.push(format!("{key} = {}", set.first().unwrap()));
        } else if set.len() <= 8 {
            result.push(format!(
                "{key} in {{{}}}",
                set.into_iter().collect::<Vec<_>>().join(", ")
            ));
        } else {
            result.push(format!("{key} · {} distinct values", set.len()));
        }
    }
    result.extend(common);
    result
}

pub(super) fn summarize(
    report: &Value,
    baseline: &CompiledProgram,
    candidate: &CompiledProgram,
) -> Vec<Group> {
    let name = report["request"].as_str().unwrap();
    let mut numeric = numeric_fields(baseline, name);
    let after = numeric_fields(candidate, name);
    numeric.retain(|p| after.contains(p));
    let changes = report["changes"].as_array().unwrap();
    #[derive(Default)]
    struct Bucket {
        indices: Vec<usize>,
        amounts: BTreeMap<String, (BigInt, BigInt)>,
    }
    let mut buckets: BTreeMap<Vec<Effect>, Bucket> = BTreeMap::new();
    for (i, change) in changes.iter().enumerate() {
        let effects = describe(change, &numeric);
        let mut bounds = vec![];
        let mut keys = vec![];
        for (effect, amount) in effects {
            if let (Effect::Numeric(path, _), Some(delta)) = (&effect, amount) {
                bounds.push((path.clone(), delta));
            }
            keys.push(effect);
        }
        let bucket = buckets.entry(keys).or_default();
        bucket.indices.push(i);
        for (path, amount) in bounds {
            let (lo, hi) = bucket
                .amounts
                .entry(path)
                .or_insert_with(|| (amount.clone(), amount.clone()));
            if amount < *lo {
                *lo = amount;
            } else if amount > *hi {
                *hi = amount;
            }
        }
    }
    let mut groups = vec![];
    for (effects, Bucket { indices, amounts }) in buckets {
        let mut labels = vec![];
        for effect in effects {
            match effect {
                Effect::Other(label) => labels.push(label),
                Effect::Numeric(key, up) => {
                    let (min, max) = &amounts[&key];
                    let direction = if up { "increased" } else { "decreased" };
                    let amount = if min == max {
                        magnitude(min)
                    } else {
                        format!("{} to {}", magnitude(min), magnitude(max))
                    };
                    labels.push(format!("{key} {direction} by {amount}"));
                }
            }
        }
        let facts = if report.get("domain").is_some() {
            observed(changes, &indices)
        } else if indices.len() == 1 {
            vec![super::condition(&changes[indices[0]])]
        } else {
            vec![]
        };
        groups.push(Group {
            title: labels.join(" · "),
            indices,
            facts,
        });
    }
    groups.sort_by_key(|g| g.indices[0]);
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_deltas_preserve_extreme_values_and_separate_directions() {
        let tiny = format!("0.{}1", "0".repeat(511));
        assert_eq!(magnitude(&scaled(&json!(tiny)).unwrap()), tiny);
        let big = "9".repeat(512);
        assert_eq!(magnitude(&scaled(&json!(format!("-{big}"))).unwrap()), big);
        let numeric = BTreeSet::from(["total".into()]);
        let diff = |a: Value, b: Value| {
            describe(
                &json!({"baseline":{"output":{"total":a,"code":"10"}},"candidate":{"output":{"total":b,"code":"20"}}}),
                &numeric,
            )
        };
        let up = diff(json!("-0.1"), json!("0.2"));
        let down = diff(json!("0.2"), json!("-0.1"));
        assert_eq!(
            magnitude(up[&Effect::Numeric("total".into(), true)].as_ref().unwrap()),
            "0.3"
        );
        assert!(down.contains_key(&Effect::Numeric("total".into(), false)));
        assert!(up.contains_key(&Effect::Other("code \"10\" → \"20\"".into())));
    }

    #[test]
    fn acceptance_and_rejection_are_distinct_from_output_changes() {
        let rejection = json!({"rejection":"assertion_failed"});
        let success = json!({"output":{"fee":0}});
        for (a, b, label) in [
            (&rejection, &success, "Previously rejected, now accepted"),
            (&success, &rejection, "Previously accepted, now rejected"),
        ] {
            let result = describe(&json!({"baseline":a,"candidate":b}), &BTreeSet::new());
            assert!(result.contains_key(&Effect::Other(label.into())));
        }
    }
}
