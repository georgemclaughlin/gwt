//! Experimental change documents compile to one exact policy-diff expectation.
//! A document describes the desired transition independently of the candidate.
use crate::{
    CompiledProgram, Type, expression,
    source::{Diagnostic, Result, Span},
    value::{MAX_DIGITS, Value, normalize},
};
use num_bigint::BigInt;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

fn invalid(span: &Span, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("change_spec", message, span)
}

struct Clause<'a> {
    text: &'a str,
    span: Span,
}

impl<'a> Clause<'a> {
    fn after(&self, prefix: &str) -> Result<&'a str> {
        self.text
            .strip_prefix(prefix)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| invalid(&self.span, format!("expected {}", prefix.trim())))
    }
    fn literal(&self, text: &str) -> Result<Value> {
        let start = text.as_ptr() as usize - self.text.as_ptr() as usize;
        let span = self.span.within(self.text, start, start + text.len());
        let checked = expression::compile(text, &span, &BTreeMap::new())?;
        expression::scalar_literal(&checked)
            .ok_or_else(|| invalid(&span, "expected a scalar literal"))
    }
}

enum Constraint {
    Exact(Value),
    Interval {
        lo: Option<BigInt>,
        hi: Option<BigInt>,
    },
}
type Facts = BTreeMap<String, (Constraint, Span)>;

fn constrain(facts: &mut Facts, line: &Clause<'_>, text: &str) -> Result<()> {
    let span = &line.span;
    let Some((path, (op, raw))) = text
        .split_once(' ')
        .and_then(|(p, r)| r.split_once(' ').map(|v| (p, v)))
    else {
        return Err(invalid(span, "expected a field, comparison and literal"));
    };
    let value = line.literal(raw)?;
    if matches!(op, "==" | "is") {
        if op == "is" && !matches!(value, Value::Boolean(_)) {
            return Err(invalid(span, "use is with true or false"));
        }
        if facts
            .insert(path.into(), (Constraint::Exact(value), span.clone()))
            .is_some()
        {
            return Err(invalid(span, "repeated or conflicting field condition"));
        }
        return Ok(());
    }
    let Value::Integer(n) = value else {
        return Err(invalid(span, "range bounds must be integers"));
    };
    let entry = facts
        .entry(path.into())
        .or_insert_with(|| (Constraint::Interval { lo: None, hi: None }, span.clone()));
    let Constraint::Interval { lo, hi } = &mut entry.0 else {
        return Err(invalid(span, "conflicting field conditions"));
    };
    match op {
        ">" | ">=" if lo.is_none() => *lo = Some(if op == ">" { n + 1 } else { n }),
        "<" | "<=" if hi.is_none() => *hi = Some(if op == "<" { n - 1 } else { n }),
        _ => return Err(invalid(span, "expected one lower and/or upper bound")),
    }
    let max = BigInt::from(10).pow(MAX_DIGITS as u32) - 1;
    if lo.as_ref().unwrap_or(&(-&max)) > hi.as_ref().unwrap_or(&max) {
        return Err(invalid(span, "empty integer interval"));
    }
    Ok(())
}

fn input(
    ty: &Type,
    path: &str,
    facts: &mut Facts,
    conditions: &mut Vec<Json>,
    span: &Span,
) -> Result<()> {
    match ty {
        Type::Optional(inner) => return input(inner, path, facts, conditions, span),
        Type::Record(fields) => {
            for (field, child) in fields {
                input(child, &format!("{path}.{field}"), facts, conditions, span)?;
            }
            return Ok(());
        }
        Type::OneOf(_) => {
            let key = format!("{path}.kind");
            let Some((Constraint::Exact(Value::Text(kind)), site)) = facts.get(&key) else {
                return Err(invalid(span, format!("select {key} with a text literal")));
            };
            let fields = ty
                .fields_for_kind(kind)
                .ok_or_else(|| invalid(site, format!("unknown {key} value")))?;
            return input(&Type::Record(fields), path, facts, conditions, span);
        }
        _ => {}
    }
    let (constraint, site) = facts
        .remove(path)
        .ok_or_else(|| invalid(span, format!("missing input condition for {path}")))?;
    if matches!(ty, Type::Integer) {
        let (lo, hi) = match constraint {
            Constraint::Interval { lo, hi } => (lo, hi),
            Constraint::Exact(Value::Integer(n)) => (Some(n.clone()), Some(n)),
            _ => return Err(invalid(&site, "expected an integer")),
        };
        let max: BigInt = BigInt::from(10).pow(MAX_DIGITS as u32) - 1;
        let lo = lo.filter(|n| n != &(-&max)).map(|n| n.to_string());
        let hi = hi.filter(|n| n != &max).map(|n| n.to_string());
        conditions.push(json!({"field":path,"min":lo,"max":hi}));
    } else {
        let Constraint::Exact(value) = constraint else {
            return Err(invalid(
                &site,
                "ranges require an unrestricted integer field",
            ));
        };
        let normalized = literal_for(ty, &value, &site)?;
        conditions.push(json!({"field":path,"equals":normalized}));
    }
    Ok(())
}

fn literal_for(ty: &Type, value: &Value, span: &Span) -> Result<Json> {
    if matches!(ty, Type::Text | Type::TextUnion(_)) && !matches!(value, Value::Text(_)) {
        return Err(invalid(span, "expected a text literal"));
    }
    if ty.decimal() && value.rational().is_none() {
        return Err(invalid(span, "expected a numeric literal"));
    }
    normalize(ty, Some(&value.json()), span)
        .map(|v| v.json())
        .map_err(|e| invalid(span, e.message))
}

// Find the end of a quoted literal before looking for the transition separator.
fn transition<'a>(line: &Clause<'_>, s: &'a str) -> Result<(&'a str, &'a str)> {
    let end = if s.starts_with('"') {
        let mut strings = serde_json::Deserializer::from_str(s).into_iter::<String>();
        if !matches!(strings.next(), Some(Ok(_))) {
            return Err(invalid(&line.span, "invalid text literal"));
        }
        strings.byte_offset()
    } else {
        s.find(' ').unwrap_or(s.len())
    };
    let next = s[end..]
        .strip_prefix(" to ")
        .ok_or_else(|| invalid(&line.span, "expected changes from VALUE to VALUE"))?;
    Ok((&s[..end], next))
}

type Effects<'a> = BTreeMap<&'a str, (&'a Clause<'a>, &'a str)>;

fn effect<'a>(effects: &mut Effects<'a>, line: &'a Clause<'a>, prefix: &str) -> Result<()> {
    let (field, action) = line
        .after(prefix)?
        .split_once(' ')
        .ok_or_else(|| invalid(&line.span, "expected output path and transition"))?;
    if effects.insert(field, (line, action)).is_some() {
        return Err(invalid(&line.span, format!("duplicate output {field}")));
    }
    Ok(())
}

fn output(ty: &Type, path: &str, effects: &mut Effects<'_>, span: &Span) -> Result<(Json, Json)> {
    if let Type::Record(fields) = ty {
        let (mut before, mut after) = (json!({}), json!({}));
        for (field, child) in fields {
            (before[field], after[field]) =
                output(child, &format!("{path}.{field}"), effects, span)?;
        }
        return Ok((before, after));
    }
    if !matches!(
        ty,
        Type::Boolean
            | Type::BooleanUnion(_)
            | Type::Integer
            | Type::IntegerUnion(_)
            | Type::Decimal
            | Type::DecimalUnion(_)
            | Type::Text
            | Type::TextUnion(_)
    ) {
        return Err(invalid(span, format!("unsupported output type for {path}")));
    }
    let (line, action) = effects
        .remove(path)
        .ok_or_else(|| invalid(span, format!("missing output {path}")))?;
    let parse = |raw| literal_for(ty, &line.literal(raw)?, &line.span);
    if let Some(raw) = action.strip_prefix("stays ") {
        let value = parse(raw)?;
        return Ok((value.clone(), value));
    }
    let values = action.strip_prefix("changes from ").ok_or_else(|| {
        invalid(
            &line.span,
            "expected changes from VALUE to VALUE or stays VALUE",
        )
    })?;
    let (old, new) = transition(line, values)?;
    let pair = (parse(old)?, parse(new)?);
    if pair.0 == pair.1 {
        return Err(invalid(&line.span, "expected different outcomes"));
    }
    Ok(pair)
}

// Conditions follow the same schema traversal. Different variant payloads
// are disjoint because their required kind discriminators differ.
fn overlap(left: &[Json], right: &[Json]) -> bool {
    let below = |a: &Json, b: &Json| match (a["max"].as_str(), b["min"].as_str()) {
        (Some(x), Some(y)) => x.parse::<BigInt>().unwrap() < y.parse::<BigInt>().unwrap(),
        _ => false,
    };
    left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| {
            a["field"] == b["field"]
                && a.get("equals") == b.get("equals")
                && !below(a, b)
                && !below(b, a)
        })
}

/// Check a standalone change document against a baseline request and produce the
/// same JSON object accepted by policy-diff --expect.
pub fn compile_change_spec(
    program: &CompiledProgram,
    request: &str,
    source: &str,
    file: &str,
) -> Result<Json> {
    let mut site = Span {
        file: file.into(),
        line: 1,
        column: 1,
        start: 0,
        end: 0,
    };
    if source.len() > 65536 {
        return Err(invalid(&site, "change document exceeds 64 KiB"));
    }
    let mut clauses = vec![];
    for raw in source.split_inclusive('\n') {
        let text = raw.trim_end();
        site.end = site.start + text.len();
        if !text.is_empty() {
            clauses.push(Clause {
                text,
                span: site.clone(),
            });
        }
        site.start += raw.len();
        site.line += 1;
    }
    site.end = site.start;
    let mut lines = clauses.iter().peekable();
    let first = lines
        .next()
        .ok_or_else(|| invalid(&site, "expected CHANGE title"))?;
    first.after("CHANGE ")?;
    let header = lines
        .next()
        .ok_or_else(|| invalid(&site, "expected REQUEST name"))?;
    if header.after("REQUEST ")? != request {
        return Err(invalid(&header.span, "request name differs from --request"));
    }
    let req = program
        .inspect()
        .requests
        .into_iter()
        .find(|r| r.name == request)
        .ok_or_else(|| invalid(&header.span, "unknown request"))?;
    let inputs: BTreeMap<_, _> = req.inputs.into_iter().map(|p| (p.name, p.ty)).collect();
    let mut changes: Vec<Json> = vec![];
    loop {
        let mut facts = Facts::new();
        let given = lines
            .next()
            .ok_or_else(|| invalid(&site, "expected GIVEN"))?;
        constrain(&mut facts, given, given.after("GIVEN ")?)?;
        while let Some(line) = lines.next_if(|l| l.text.starts_with("AND ")) {
            constrain(&mut facts, line, line.after("AND ")?)?;
        }
        let mut conditions = vec![];

        for (path, ty) in &inputs {
            input(ty, path, &mut facts, &mut conditions, &given.span)?;
        }
        if let Some((path, (_, span))) = facts.first_key_value() {
            return Err(invalid(span, format!("unknown or inactive input {path}")));
        }
        let then = lines
            .next()
            .ok_or_else(|| invalid(&site, "expected THEN"))?;
        let mut effects = Effects::new();
        effect(&mut effects, then, "THEN ")?;
        while let Some(line) = lines.next_if(|l| l.text.starts_with("AND ")) {
            effect(&mut effects, line, "AND ")?;
        }
        let (mut before, mut after) = (json!({}), json!({}));
        for p in &req.outputs {
            (before[p.name], after[p.name]) = output(p.ty, p.name, &mut effects, &then.span)?;
        }
        if let Some((path, (line, _))) = effects.first_key_value() {
            return Err(invalid(&line.span, format!("unknown output {path}")));
        }
        if before == after {
            return Err(invalid(&then.span, "at least one output must change"));
        }
        if changes
            .iter()
            .any(|c| overlap(c["where"].as_array().unwrap(), &conditions))
        {
            return Err(invalid(&given.span, "region overlaps an earlier GIVEN"));
        }
        changes.push(
            json!({"where":conditions,"baseline":{"output":before},"candidate":{"output":after}}),
        );
        if !lines.peek().is_some_and(|l| l.text.starts_with("GIVEN ")) {
            break;
        }
    }
    let preserve = lines
        .next()
        .ok_or_else(|| invalid(&site, "expected PRESERVE OTHERWISE"))?;
    if preserve.text != "PRESERVE OTHERWISE" {
        return Err(invalid(&preserve.span, "expected PRESERVE OTHERWISE"));
    }
    if let Some(extra) = lines.next() {
        return Err(invalid(
            &extra.span,
            "unexpected clause after PRESERVE OTHERWISE",
        ));
    }
    Ok(json!({"request":request,"changes":changes}))
}
