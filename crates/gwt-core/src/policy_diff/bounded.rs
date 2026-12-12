//! Explicit finite request domains. Each region is one normalized request.
//! Count before expanding, then materialize one request at a time.
use super::{MAX_REGIONS, partition::Cell};
use crate::source::{Diagnostic, Result, Span};
use crate::value::{Type, checked_numeric, normalize};
use num_traits::Zero;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};

enum Choices {
    Values(Vec<Json>),
    Fields(BTreeMap<String, Domain>),
    Lists(Box<Domain>),
}

pub(super) struct Domain {
    choices: Choices,
    pub count: usize,
    // Conservative per-request limits, including repeated nested lists.
    nodes: usize,
    bytes: usize,
}

fn invalid(span: &Span, message: &str) -> Diagnostic {
    Diagnostic::new("policy_diff_domain", message, span)
}

fn check_count(n: usize, span: &Span) -> Result<()> {
    if !(1..=MAX_REGIONS).contains(&n) {
        return Err(invalid(span, "domain must contain 1 through 1024 inputs"));
    }
    Ok(())
}

impl Domain {
    pub fn new(spec: &Json, ty: &Type, span: &Span) -> Result<Self> {
        crate::validate_input_shape(spec, span)?;
        if serde_json::to_vec(spec).expect("JSON").len() > 65536 {
            return Err(invalid(span, "domain exceeds 64 KiB"));
        }
        // Normalization can fill in omitted optional fields. Account for the
        // retained choices as well as the largest expanded request.
        let mut remaining = crate::value::MAX_VALUE_NODES;
        Self::build(spec, ty, span, &mut remaining)
    }

    fn build(spec: &Json, ty: &Type, span: &Span, remaining: &mut usize) -> Result<Self> {
        let bad = || {
            invalid(
                span,
                "expected values, fields, range, or items with maxLength matching the request type",
            )
        };
        let obj = spec.as_object().ok_or_else(bad)?;
        let domain = match (obj.len(), ty) {
            (1, _) if obj.contains_key("values") => {
                let values = obj["values"].as_array().ok_or_else(bad)?;
                check_count(values.len(), span)?;
                let mut seen = BTreeSet::new();
                let mut normalized = vec![];
                let mut nodes = 0;
                let mut bytes = 0;
                for raw in values {
                    let value =
                        normalize(ty, Some(raw), span).map_err(|d| invalid(span, &d.message))?;
                    let (size, len) = crate::value::value_size(&value, 0, span)?;
                    *remaining = remaining
                        .checked_sub(size)
                        .ok_or_else(|| invalid(span, "normalized choices exceed 16384 nodes"))?;
                    nodes = nodes.max(size);
                    bytes = bytes.max(len);
                    let value = value.json();
                    if !seen.insert(value.to_string()) {
                        return Err(invalid(span, "duplicate normalized domain value"));
                    }
                    normalized.push(value);
                }
                Self {
                    count: normalized.len(),
                    choices: Choices::Values(normalized),
                    nodes,
                    bytes,
                }
            }
            (1, Type::Integer | Type::Decimal) if obj.contains_key("range") => {
                let range = obj["range"]
                    .as_object()
                    .filter(|r| r.len() == 3)
                    .ok_or_else(bad)?;
                let number = |key: &str| {
                    normalize(ty, range.get(key), span)
                        .map_err(|d| invalid(span, &d.message))?
                        .rational()
                        .ok_or_else(bad)
                };
                let mut n = number("from")?;
                let end = number("through")?;
                let step = number("step")?;
                if step <= num_rational::BigRational::zero() || n > end {
                    return Err(invalid(
                        span,
                        "range requires from <= through and positive step",
                    ));
                }
                let mut values = vec![];
                let mut bytes = 0;
                while n <= end {
                    check_count(values.len() + 1, span)?;
                    let v = checked_numeric(n.clone(), ty, span)?.json();
                    // Computed decimals may require one more digit than host inputs allow.
                    normalize(ty, Some(&v), span)?;
                    bytes = bytes.max(v.to_string().len());
                    *remaining = remaining
                        .checked_sub(1)
                        .ok_or_else(|| invalid(span, "normalized choices exceed 16384 nodes"))?;
                    values.push(v);
                    n += &step;
                }
                Self {
                    count: values.len(),
                    choices: Choices::Values(values),
                    nodes: 1,
                    bytes,
                }
            }
            (1, Type::Record(types)) if obj.contains_key("fields") => {
                let fields = obj["fields"].as_object().ok_or_else(bad)?;
                if fields.len() != types.len() {
                    return Err(invalid(span, "specify every request field exactly once"));
                }
                let mut children = BTreeMap::new();
                let (mut count, mut nodes, mut bytes) = (1, 1, 2);
                for (name, field_ty) in types {
                    let child =
                        Self::build(fields.get(name).ok_or_else(bad)?, field_ty, span, remaining)
                            .map_err(|mut d| {
                            d.message = format!("{name}: {}", d.message);
                            d
                        })?;
                    count *= child.count;
                    check_count(count, span)?;
                    nodes += child.nodes;
                    bytes += child.bytes + name.len() * 6 + 4;
                    children.insert(name.clone(), child);
                }
                Self {
                    count,
                    choices: Choices::Fields(children),
                    nodes,
                    bytes,
                }
            }
            (2, Type::List(item)) if obj.contains_key("items") => {
                let length = obj
                    .get("maxLength")
                    .and_then(Json::as_u64)
                    .filter(|n| *n <= 32)
                    .ok_or_else(|| {
                        invalid(span, "maxLength must be an integer from 0 through 32")
                    })? as usize;
                let child = Self::build(&obj["items"], item, span, remaining)?;
                let mut count = 1;
                for _ in 0..length {
                    count = 1 + count * child.count;
                    check_count(count, span)?;
                }
                Self {
                    count,
                    nodes: 1 + length * child.nodes,
                    bytes: 2 + length * (1 + child.bytes),
                    choices: Choices::Lists(Box::new(child)),
                }
            }
            _ => return Err(bad()),
        };
        if domain.nodes > crate::value::MAX_VALUE_NODES
            || domain.bytes > crate::value::MAX_VALUE_BYTES
        {
            return Err(invalid(span, "expanded request exceeds the value budget"));
        }
        Ok(domain)
    }

    fn value(&self, mut index: usize) -> Json {
        match &self.choices {
            Choices::Values(values) => values[index].clone(),
            Choices::Fields(fields) => Json::Object(
                fields
                    .iter()
                    .map(|(key, child)| {
                        let v = child.value(index % child.count);
                        index /= child.count;
                        (key.clone(), v)
                    })
                    .collect(),
            ),
            Choices::Lists(item) => {
                // Zero denotes the empty list. Every other index selects a head
                // and a strictly smaller tail index, including repeated items.
                let mut list = vec![];
                while index > 0 {
                    index -= 1;
                    list.push(item.value(index % item.count));
                    index /= item.count;
                }
                Json::Array(list)
            }
        }
    }

    pub fn cell(&self, index: usize) -> Cell {
        let witness = self.value(index);
        let conditions = witness
            .as_object()
            .expect("request record")
            .iter()
            .map(|(key, value)| json!({"field":key,"equals":value}))
            .collect();
        Cell {
            conditions,
            edge: witness.clone(),
            longest: witness.clone(),
            witness,
        }
    }
}
