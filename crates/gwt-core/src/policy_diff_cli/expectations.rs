//! Explain the exact expectation gate without changing its result or witness numbering.
use super::{condition, escape};
use num_bigint::BigInt;
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Matched,
    Unexpected,
    Missing,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Matched => "Matched",
            Self::Unexpected => "Unexpected",
            Self::Missing => "Missing",
        }
    }
}

struct Part {
    expected: Option<usize>,
    actual: Option<usize>,
    // Inclusive subrange for a single integer dimension, when the bounds differ.
    band: Option<(usize, BigInt, BigInt)>,
}

impl Part {
    fn status(&self) -> Status {
        match (self.expected, self.actual) {
            (Some(_), Some(_)) => Status::Matched,
            (None, Some(_)) => Status::Unexpected,
            _ => Status::Missing,
        }
    }
}

pub(super) struct Review {
    expected: Value,
    parts: Vec<Part>,
    warning: Option<&'static str>,
}

fn valid_entry(entry: &Value) -> bool {
    let outcome = |v: &Value| {
        v.as_object().is_some_and(|o| {
            o.len() == 1 && (v["output"].is_object() || v["rejection"] == "assertion_failed")
        })
    };
    entry.as_object().is_some_and(|o| o.len() == 3)
        && outcome(&entry["baseline"])
        && outcome(&entry["candidate"])
        && entry["where"].as_array().is_some_and(|fields| {
            fields.iter().all(|f| {
                let Some(map) = f.as_object() else {
                    return false;
                };
                if !f["field"].is_string() {
                    return false;
                }
                let bound = |k: &str| map.get(k).is_some_and(|v| v.is_null() || v.is_string());
                (map.len() == 2 && map.contains_key("equals"))
                    || (map.len() == 3
                        && ((bound("min") && bound("max"))
                            || (bound("decimalAbove") && bound("decimalBelow"))))
            })
        })
}

// An exact signature retains both outcomes and every other condition. Only
// one integer axis can be split. Never generalize across flags or list inputs.
#[derive(Default)]
struct Bucket {
    exact: [Option<usize>; 2],
    axis: Option<usize>,
    // At each boundary, stop the previous interval before starting the next.
    boundaries: BTreeMap<BigInt, [Event; 2]>,
}

#[derive(Default)]
struct Event {
    end: bool,
    start: Option<usize>,
}

fn insert(
    buckets: &mut BTreeMap<String, Bucket>,
    entry: &Value,
    side: usize,
    index: usize,
) -> Option<()> {
    let fields = entry["where"].as_array()?;
    let mut axes = fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.get("min").is_some());
    if let Some((axis, f)) = axes.next().filter(|_| axes.next().is_none()) {
        let limit: BigInt = BigInt::from(10).pow(512) - 1;
        let integer = |v: &Value, edge: BigInt| {
            if v.is_null() {
                return Some(edge);
            }
            let s = v.as_str()?;
            if s.len() > 513 {
                return None;
            }
            let n = s.parse::<BigInt>().ok()?;
            (n.to_string() == s && n >= -&limit && n <= limit).then_some(n)
        };
        let lo = integer(&f["min"], -&limit)?;
        let hi = integer(&f["max"], limit.clone())?;
        if lo > hi {
            return None;
        }
        let mut key = entry.clone();
        key["where"][axis]["min"] = Value::Null;
        key["where"][axis]["max"] = Value::Null;
        let bucket = buckets.entry(key.to_string()).or_default();
        bucket.axis = Some(axis);
        let start = &mut bucket.boundaries.entry(lo).or_default()[side].start;
        if start.replace(index).is_some() {
            return None;
        }
        bucket.boundaries.entry(hi + 1).or_default()[side].end = true;
    } else {
        let bucket = buckets.entry(entry.to_string()).or_default();
        if bucket.exact[side].replace(index).is_some() {
            return None;
        }
    }
    Some(())
}

fn reconcile(expected: &[Value], actual: &[Value]) -> Option<Vec<Part>> {
    let mut buckets = BTreeMap::new();
    for (side, entries) in [expected, actual].into_iter().enumerate() {
        for (index, entry) in entries.iter().enumerate() {
            insert(&mut buckets, entry, side, index)?;
        }
    }
    let mut parts = vec![];
    for bucket in buckets.into_values() {
        let Some(axis) = bucket.axis else {
            let [expected, actual] = bucket.exact;
            parts.push(Part {
                expected,
                actual,
                band: None,
            });
            continue;
        };
        let mut active = [None, None];
        let mut edges = bucket.boundaries.into_iter().peekable();
        while let Some((lo, events)) = edges.next() {
            for (slot, event) in active.iter_mut().zip(events) {
                if event.end {
                    *slot = None;
                }
                if let Some(index) = event.start {
                    if slot.replace(index).is_some() {
                        return None;
                    }
                }
            }
            if active == [None, None] {
                continue;
            }
            let (next, _) = edges.peek()?;
            parts.push(Part {
                expected: active[0],
                actual: active[1],
                band: Some((axis, lo, next - 1)),
            });
        }
    }
    parts.sort_by_key(|p| (p.actual, p.expected));
    Some(parts)
}

impl Review {
    pub fn new(expected: Value, observed: &Value) -> Self {
        let mut review = Self {
            expected,
            parts: vec![],
            warning: None,
        };
        let e = &review.expected;
        if e.get("request") != observed.get("request") {
            review.warning =
                Some("Request mismatch. These expectations belong to a different request.");
        } else if e.get("domain") != observed.get("domain") {
            review.warning = Some(
                "Domain mismatch. These expectations cover a different set or specification of inputs.",
            );
        } else if e.as_object().map(|o| o.len()) != observed.as_object().map(|o| o.len())
            || !e["changes"]
                .as_array()
                .is_some_and(|rows| rows.len() <= 1024 && rows.iter().all(valid_entry))
        {
            review.warning = Some(
                "Invalid expectation format. Check the request, changes and region conditions.",
            );
        } else if let Some(parts) = reconcile(
            e["changes"].as_array().unwrap(),
            observed["changes"].as_array().unwrap(),
        ) {
            if e != observed && parts.iter().all(|p| p.status() == Status::Matched) {
                review.warning = Some(
                    "The outcomes agree, but entry order or region boundaries differ. The exact expectation check failed.",
                );
            }
            review.parts = parts;
        } else {
            review.warning = Some(
                "Invalid expectation entries. Check integer bounds, duplicates and overlapping ranges.",
            );
        }
        review
    }

    pub fn badge(&self, index: usize) -> &'static str {
        if self.warning.is_some() && self.parts.is_empty() {
            return "Unassessed";
        }
        let mut matched = false;
        let mut extra = false;
        for part in self.parts.iter().filter(|p| p.actual == Some(index)) {
            if part.expected.is_some() {
                matched = true;
            } else {
                extra = true;
            }
        }
        match (matched, extra) {
            (true, true) => "Partly unexpected",
            (true, false) => "Matched",
            _ => "Unexpected",
        }
    }

    fn detail(&self, report: &Value, part: &Part) -> (String, String) {
        let source = if let Some(i) = part.actual {
            &report["changes"][i]
        } else {
            &self.expected["changes"][part.expected.unwrap()]
        };
        let mut entry = serde_json::json!({"where":source["where"]});
        if let Some((axis, lo, hi)) = &part.band {
            let field = &mut entry["where"][*axis];
            let max: BigInt = BigInt::from(10).pow(512) - 1;
            if lo == hi || lo != &(-&max) {
                field["min"] = Value::String(lo.to_string());
            }
            if lo == hi || hi != &max {
                field["max"] = Value::String(hi.to_string());
            }
        }
        let mut text = condition(&entry);
        if let Some(i) = part.expected {
            write!(text, " · expectation {}", i + 1).unwrap();
        }
        if let Some(i) = part.actual {
            write!(text, " · change {}", i + 1).unwrap();
        }
        let outcome = |v: &Value| {
            if let Some(output) = v.get("output") {
                output.to_string()
            } else {
                "Rejected".to_owned()
            }
        };
        let change = format!(
            "{} → {}",
            outcome(&source["baseline"]),
            outcome(&source["candidate"])
        );
        (text, change)
    }

    pub fn render(&self, report: &Value, html: bool) -> String {
        let mut out = if html {
            String::from("<section class=intent><h3>Expected changes</h3>")
        } else {
            String::from("\n\nExpected changes")
        };
        if let Some(reason) = self.warning {
            if html {
                write!(out, "<p class=notice>{reason}</p>").unwrap();
            } else {
                write!(out, "\n{reason}").unwrap();
            }
        }
        if self.warning.is_none() || !self.parts.is_empty() {
            if html {
                out.push_str("<p class=scope>Each row compares the baseline with the proposed outcome. Missing rows show the expected outcome. Integer ranges can split where the two policies and expectations differ.</p><div class=intent-list>");
            }
            for status in [Status::Unexpected, Status::Missing, Status::Matched] {
                let parts: Vec<_> = self.parts.iter().filter(|p| p.status() == status).collect();
                let label = status.label();
                let count = parts.len();
                if html {
                    let open = if count > 0 && status != Status::Matched {
                        " open"
                    } else {
                        ""
                    };
                    write!(out,"<details class=intent-category data-result={label}{open}><summary>{label} · {count}</summary>").unwrap();
                    if count == 0 {
                        out.push_str("<p>None</p>");
                    }
                } else {
                    write!(out, "\n{label} · {count}").unwrap();
                }
                for part in parts {
                    let (detail, change) = self.detail(report, part);
                    if html {
                        write!(
                            out,
                            "<div class=intent-row>{}<pre>{}</pre>",
                            escape(&detail),
                            escape(&change)
                        )
                        .unwrap();
                        if let Some(i) = part.actual {
                            write!(out, " <a href=\"#evidence-{}\">Inspect evidence</a>", i + 1)
                                .unwrap();
                        }
                        out.push_str("</div>");
                    } else {
                        write!(out, "\n  {detail}\n    {change}").unwrap();
                    }
                }
                if html {
                    out.push_str("</details>");
                }
            }
            if html {
                out.push_str("</div>");
            }
        }
        if html {
            write!(out,"<details class=meta><summary>Expectation file</summary><pre>{}</pre></details></section>",escape(&self.expected.to_string())).unwrap();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(lo: i32, hi: i32) -> Value {
        json!({"where":[{"field":"days","min":lo.to_string(),"max":hi.to_string()}],
            "baseline":{"output":{"decision":"deny"}},"candidate":{"output":{"decision":"refund"}}})
    }
    fn report(changes: Vec<Value>) -> Value {
        json!({"request":"refund","changes":changes})
    }

    #[test]
    fn integer_boundaries_split_without_inventing_new_witnesses() {
        let expected = report(vec![entry(31, 45)]);
        let observed = report(vec![entry(30, 38), entry(40, 46)]);
        let review = Review::new(expected, &observed);
        let text = review.render(&observed, false);
        assert!(text.contains("Unexpected · 2"));
        assert!(text.contains("days = 30 · change 1"));
        assert!(text.contains("days = 46 · change 2"));
        assert!(text.contains("Missing · 1\n  days = 39 · expectation 1"));
        assert!(text.contains("Matched · 2"));
        assert!(text.contains("31 <= days <= 38 · expectation 1 · change 1"));
        assert!(text.contains("40 <= days <= 45 · expectation 1 · change 2"));
        assert_eq!(review.badge(0), "Partly unexpected");
        assert_eq!(review.badge(1), "Partly unexpected");
    }

    #[test]
    fn ordering_and_repartition_do_not_imply_behavioral_differences() {
        let observed = report(vec![entry(31, 35), entry(36, 45)]);
        for expected in [
            report(vec![entry(31, 45)]),
            report(vec![entry(36, 45), entry(31, 35)]),
        ] {
            let review = Review::new(expected, &observed);
            let text = review.render(&observed, false);
            assert!(text.contains("exact expectation check failed"));
            assert!(text.contains("Unexpected · 0\nMissing · 0\nMatched · 2"));
        }
    }

    #[test]
    fn different_outcomes_are_both_missing_and_unexpected_and_escaped() {
        let mut wanted = entry(31, 45);
        wanted["candidate"]["output"]["decision"] = json!("</pre><script>bad</script>");
        let observed = report(vec![entry(31, 45)]);
        let review = Review::new(report(vec![wanted]), &observed);
        let html = review.render(&observed, true);
        assert_eq!(review.badge(0), "Unexpected");
        assert!(html.contains("Missing · 1"));
        assert!(html.contains("Unexpected · 1"));
        assert!(html.contains("Matched · 0"));
        assert!(html.contains("&lt;script&gt;bad"));
        assert!(!html.contains("<script>"));
        assert_eq!(html.matches("Inspect evidence").count(), 1);
    }

    #[test]
    fn incomparable_or_malformed_expectations_never_label_changes_as_matched() {
        let observed = report(vec![entry(31, 45)]);
        let mut other = observed.clone();
        other["request"] = json!("other");
        let mut bounded = observed.clone();
        bounded["domain"] = json!({"values":[{}]});
        for expected in [
            other,
            bounded,
            report(vec![json!({})]),
            report(vec![entry(4, 3)]),
            report(vec![entry(31, 45), entry(42, 50)]),
        ] {
            let review = Review::new(expected, &observed);
            assert_eq!(review.badge(0), "Unassessed");
            assert!(!review.render(&observed, false).contains("Matched ·"));
        }
    }

    #[test]
    fn identical_bounded_inputs_use_exact_rows_including_nested_lists() {
        let mut e = entry(1, 1);
        e["where"] = json!([{"field":"lines","equals":[{"cost":"20.50"}]}]);
        let mut other = e.clone();
        other["where"][0]["equals"][0]["cost"] = json!("20.51");
        let expected = report(vec![e.clone()]);
        let observed = report(vec![other, e]);
        let review = Review::new(expected, &observed);
        assert_eq!(review.badge(0), "Unexpected");
        assert_eq!(review.badge(1), "Matched");
        assert!(
            review
                .render(&observed, true)
                .contains("href=\"#evidence-2\"")
        );
    }
}
