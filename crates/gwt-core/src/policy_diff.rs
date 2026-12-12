//! Compare declared request outputs and domain rejections on constant-outcome regions.
mod analysis;
mod bounded;
mod decimal;
mod partition;

use crate::ProgramLimits;
use crate::program::{CompiledProgram, Request};
use crate::source::{Diagnostic, Result, Span};
use num_bigint::BigInt;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(PartialEq, Eq)]
enum Axis {
    Finite,
    Decimal(BTreeSet<num_rational::BigRational>),
    Integer(BTreeSet<BigInt>),
}
const MAX_REGIONS: usize = 1024;
type Axes = BTreeMap<Vec<String>, Axis>;

fn unsupported(span: &Span, reason: &str) -> Diagnostic {
    Diagnostic::new("policy_diff_unsupported", reason, span)
}

fn request<'a>(program: &'a CompiledProgram, name: &str) -> Result<&'a Request> {
    program
        .requests
        .iter()
        .find(|r| r.name == name)
        .ok_or_else(|| {
            Diagnostic::new(
                "unknown_request",
                format!("unknown request '{name}'"),
                &program.span,
            )
        })
}

fn revision<T>(side: &str, result: Result<T>) -> Result<T> {
    result.map_err(|mut diagnostic| {
        diagnostic.message = format!("{side}: {}", diagnostic.message);
        diagnostic
    })
}

struct Observation {
    outcome: Json,
    events: Vec<crate::Event>,
}

fn observe(program: &CompiledProgram, name: &str, input: &Json) -> Result<Observation> {
    let run = program.run_request(name, input, ProgramLimits::default());
    let outcome = match run.diagnostic {
        None => json!({"output":run.result}),
        Some(d) if d.code == "assertion_failed" => json!({"rejection":d.code}),
        Some(d) => {
            return Err(Diagnostic::new(
                "policy_diff_inconclusive",
                format!("witness execution stopped: {}: {}", d.code, d.message),
                &d.span,
            ));
        }
    };
    Ok(Observation {
        outcome,
        events: run.events,
    })
}

// Meter each rule as it is added. A loop can point to the same long source
// excerpt many times even though the runtime evidence only stores spans.
fn charge(value: &Json, remaining: &mut usize, comma: bool, span: &Span) -> Result<()> {
    let excess = || unsupported(span, "change report exceeds eight MiB");
    let bytes = crate::review::size(value, *remaining).map_err(|_| excess())?;
    *remaining = remaining
        .checked_sub(bytes + usize::from(comma))
        .ok_or_else(excess)?;
    Ok(())
}

fn rules(
    program: &CompiledProgram,
    events: Vec<crate::Event>,
    remaining: &mut usize,
) -> Result<Json> {
    let mut rules = vec![];
    for e in events.into_iter().filter(|e| {
        matches!(
            e.operation.as_str(),
            "branch"
                | "else selected"
                | "set"
                | "add"
                | "subtract"
                | "append"
                | "rounded division"
                | "collection item"
                | "collection selection"
                | "sum"
                | "count"
                | "initialize field"
                | "assert"
                | "return"
                | "value branch"
                | "kind branch"
        )
    }) {
        let text = program.source_bundle().and_then(|bundle| {
            bundle
                .modules
                .get(&e.span.file)?
                .get(e.span.start..e.span.end)
        });
        let rule = json!({"operation":e.operation,"span":e.span,"text":text,"value":e.value});
        charge(&rule, remaining, !rules.is_empty(), &e.span)?;
        rules.push(rule);
    }
    Ok(Json::Array(rules))
}

/// Compare one request in two compiled revisions using their common normalized input domain.
pub fn compare_policies(
    baseline: &CompiledProgram,
    candidate: &CompiledProgram,
    name: &str,
) -> Result<Json> {
    compare(baseline, candidate, name, None)
}

/// Exhaustively compare only the normalized requests described by an explicit finite domain.
pub fn compare_bounded_policies(
    baseline: &CompiledProgram,
    candidate: &CompiledProgram,
    name: &str,
    domain: &Json,
) -> Result<Json> {
    compare(baseline, candidate, name, Some(domain))
}

fn compare(
    baseline: &CompiledProgram,
    candidate: &CompiledProgram,
    name: &str,
    domain: Option<&Json>,
) -> Result<Json> {
    let before = revision("baseline", request(baseline, name))?;
    let after = revision("candidate", request(candidate, name))?;
    let contract = |r: &Request| {
        r.inputs
            .iter()
            .map(|(p, _)| (p.name.clone(), p.ty.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let inputs = contract(before);
    if inputs != contract(after) {
        return Err(unsupported(&after.span, "request input contracts differ"));
    }
    let (count, make_cell): (usize, Box<dyn Fn(usize) -> partition::Cell>) =
        if let Some(spec) = domain {
            let inputs = bounded::Domain::new(spec, &crate::Type::Record(inputs), &before.span)?;
            (inputs.count, Box::new(move |i| inputs.cell(i)))
        } else {
            let mut axes = revision("baseline", analysis::inputs(before))?;
            revision("baseline", analysis::analyze(baseline, before, &mut axes))?;
            revision("candidate", analysis::analyze(candidate, after, &mut axes))?;
            let partition = partition::Partition::new(&axes, &inputs, &before.span)?;
            (partition.count, Box::new(move |i| partition.cell(i)))
        };
    let mut changes = vec![];
    let mut remaining = 8 * 1024 * 1024 - 2; // changes array brackets
    for i in 0..count {
        let cell = make_cell(i);
        let old = revision("baseline", observe(baseline, name, &cell.witness))?;
        let new = revision("candidate", observe(candidate, name, &cell.witness))?;
        let changed = old.outcome != new.outcome;
        let mut witnesses = vec![&cell.witness];
        // A large integer can cost more evidence bytes than a compact witness.
        // Check the coordinate-wise widest input even for an unchanged region.
        let mut checks = Vec::new();
        if cell.longest != cell.witness {
            checks.push(&cell.longest);
        }
        if changed && cell.edge != cell.witness && cell.edge != cell.longest {
            checks.push(&cell.edge);
        }
        for input in checks {
            if old.outcome != revision("baseline", observe(baseline, name, input))?.outcome
                || new.outcome != revision("candidate", observe(candidate, name, input))?.outcome
            {
                return Err(Diagnostic::new(
                    "policy_diff_inconclusive",
                    "native outcomes varied inside a proposed region",
                    &before.span,
                ));
            }
        }
        if changed {
            if cell.edge != cell.witness {
                witnesses.push(&cell.edge);
            }
            let mut change = json!({"where":cell.conditions, "baseline":old.outcome, "candidate":new.outcome,
                "witnesses":witnesses,"rules":{"baseline":[],"candidate":[]}});
            charge(&change, &mut remaining, !changes.is_empty(), &before.span)?;
            change["rules"]["baseline"] = rules(baseline, old.events, &mut remaining)?;
            change["rules"]["candidate"] = rules(candidate, new.events, &mut remaining)?;
            changes.push(change);
        }
    }
    let mut report = json!({"kind":"gwt.policy-diff","schemaVersion":1,"ok":true,"request":name,
        "baseline":baseline.identity(),"candidate":candidate.identity(),"integerDigits":crate::value::MAX_DIGITS,
        "regionsCompared":count,"changedRegions":changes.len(),"changes":changes});
    if let Some(domain) = domain {
        report["kind"] = json!("gwt.bounded-policy-diff");
        report["domain"] = domain.clone();
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_budget_counts_escaped_text_and_separators() {
        let span = Span {
            file: "policy.gwt".into(),
            start: 0,
            end: 1,
            line: 1,
            column: 1,
        };
        let item = json!({"text":"é\n\""});
        let mut remaining = serde_json::to_vec(&json!([item, item])).unwrap().len() - 2;
        charge(&item, &mut remaining, false, &span).unwrap();
        charge(&item, &mut remaining, true, &span).unwrap();
        assert_eq!(remaining, 0);
        assert!(charge(&item, &mut remaining, true, &span).is_err());
    }
}
