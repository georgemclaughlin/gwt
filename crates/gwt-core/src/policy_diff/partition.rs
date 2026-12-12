use super::{Axes, Axis, unsupported};
use crate::source::{Result, Span};
use crate::value::{MAX_DIGITS, Type, Value};
use num_bigint::BigInt;
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;

// Half-open intervals allow adjacent bands to share a boundary without sharing a value.
#[derive(Clone, Debug)]
struct Band<T> {
    start: T,
    end: T,
}

impl<T: Ord + Clone> Band<T> {
    fn split(self, cut: T) -> (Self, Option<Self>) {
        if cut <= self.start || cut >= self.end {
            return (self, None);
        }
        (
            Self {
                start: self.start,
                end: cut.clone(),
            },
            Some(Self {
                start: cut,
                end: self.end,
            }),
        )
    }
}

#[derive(Clone)]
pub(super) struct Choice {
    pub(super) condition: Json,
    pub(super) near: Json,
    pub(super) far: Json,
    pub(super) longest: Json,
}

impl Choice {
    fn integer(field: &str, band: Band<BigInt>, first: &BigInt, end: &BigInt) -> Self {
        let high: BigInt = &band.end - 1;
        let lo_open = &band.start == first;
        let hi_open = &band.end == end;
        let low_json = Value::Integer(band.start.clone()).json();
        let high_json = Value::Integer(high.clone()).json();
        // The widest signed decimal spelling maximizes this input's evidence bytes.
        let longest = if band.start.to_string().len() >= high.to_string().len() {
            low_json.clone()
        } else {
            high_json.clone()
        };
        let (near, far) = match (lo_open, hi_open) {
            (true, true) => (json!(0), json!(0)),
            (true, false) => (high_json.clone(), high_json),
            (false, true) => (low_json.clone(), low_json),
            _ => (low_json, high_json),
        };
        let min = (!lo_open).then(|| band.start.to_string());
        let max = (!hi_open).then(|| high.to_string());
        Self {
            condition: json!({"field":field, "min":min, "max":max}),
            near,
            far,
            longest,
        }
    }
}

// Products combine independent fields. Alternatives select only the active payload,
// so an absent value or an inactive kind never contributes phantom combinations.
enum Domain {
    Leaf(Vec<String>, Vec<Choice>),
    Product(Vec<Partition>),
    Alternatives(Vec<Partition>),
}

pub(super) struct Partition {
    domain: Domain,
    pub count: usize,
}

pub(super) struct Cell {
    pub conditions: Vec<Json>,
    pub witness: Json,
    pub edge: Json,
    pub longest: Json,
}

impl Partition {
    pub fn new(axes: &Axes, fields: &BTreeMap<String, Type>, span: &Span) -> Result<Self> {
        Self::record(axes, fields, &[], span)
    }

    fn checked(domain: Domain, count: usize, span: &Span) -> Result<Self> {
        if count == 0 || count > super::MAX_REGIONS {
            return Err(unsupported(span, "partition exceeds 1024 regions"));
        }
        Ok(Self { domain, count })
    }

    fn record(
        axes: &Axes,
        fields: &BTreeMap<String, Type>,
        path: &[String],
        span: &Span,
    ) -> Result<Self> {
        let mut children = vec![];
        let mut count = 1;
        for (name, ty) in fields {
            let mut child = path.to_vec();
            child.push(name.clone());
            let part = Self::field(axes, ty, child, span)?;
            count *= part.count;
            if count > super::MAX_REGIONS {
                return Err(unsupported(span, "partition exceeds 1024 regions"));
            }
            children.push(part);
        }
        Self::checked(Domain::Product(children), count, span)
    }

    fn field(axes: &Axes, ty: &Type, path: Vec<String>, span: &Span) -> Result<Self> {
        let field = path.join(".");
        let exact = |v: Json| Choice {
            condition: json!({"field":field,"equals":v}),
            near: v.clone(),
            far: v.clone(),
            longest: v,
        };
        let choices = match ty {
            Type::Record(fields) => return Self::record(axes, fields, &path, span),
            Type::Optional(inner) => {
                let absent =
                    Self::checked(Domain::Leaf(path.clone(), vec![exact(Json::Null)]), 1, span)?;
                let present = Self::field(axes, inner, path, span)?;
                let count = 1 + present.count;
                return Self::checked(Domain::Alternatives(vec![absent, present]), count, span);
            }
            Type::OneOf(variants) => {
                let mut parts = vec![];
                let mut count = 0;
                for kind in variants.keys() {
                    let fields = ty.fields_for_kind(kind).expect("declared kind");
                    let part = Self::record(axes, &fields, &path, span)?;
                    count += part.count;
                    if count > super::MAX_REGIONS {
                        return Err(unsupported(span, "partition exceeds 1024 regions"));
                    }
                    parts.push(part);
                }
                return Self::checked(Domain::Alternatives(parts), count, span);
            }
            Type::Boolean => vec![exact(json!(false)), exact(json!(true))],
            Type::BooleanUnion(v) => v.iter().map(|b| exact(json!(b))).collect(),
            Type::IntegerUnion(v) => v
                .iter()
                .map(|n| exact(serde_json::from_str(n).expect("checked integer")))
                .collect(),
            Type::TextUnion(v) | Type::DecimalUnion(v) => {
                v.iter().map(|s| exact(json!(s))).collect()
            }
            Type::Decimal => {
                let Axis::Decimal(cuts) = &axes[&path] else {
                    unreachable!("checked decimal axis")
                };
                super::decimal::choices(&field, cuts)
            }
            Type::Integer => {
                let Axis::Integer(cuts) = &axes[&path] else {
                    unreachable!("checked integer axis")
                };
                let end = BigInt::from(10).pow(MAX_DIGITS as u32);
                let first: BigInt = 1 - &end;
                let mut tail = Band {
                    start: first.clone(),
                    end: end.clone(),
                };
                let mut choices = vec![];
                for cut in cuts {
                    let (left, right) = tail.split(cut.clone());
                    if let Some(right) = right {
                        choices.push(Choice::integer(&field, left, &first, &end));
                        tail = right;
                    } else {
                        tail = left;
                    }
                }
                choices.push(Choice::integer(&field, tail, &first, &end));
                choices
            }
            _ => return Err(unsupported(span, "unsupported input domain")),
        };
        let count = choices.len();
        Self::checked(Domain::Leaf(path, choices), count, span)
    }

    pub fn cell(&self, index: usize) -> Cell {
        let mut cell = Cell {
            conditions: vec![],
            witness: json!({}),
            edge: json!({}),
            longest: json!({}),
        };
        self.fill(&mut cell, index);
        cell
    }

    fn fill(&self, cell: &mut Cell, mut index: usize) {
        match &self.domain {
            Domain::Product(children) => {
                for child in children {
                    child.fill(cell, index % child.count);
                    index /= child.count;
                }
            }
            Domain::Alternatives(children) => {
                for child in children {
                    if index < child.count {
                        child.fill(cell, index);
                        break;
                    }
                    index -= child.count;
                }
            }
            Domain::Leaf(path, choices) => {
                let choice = &choices[index];
                cell.conditions.push(choice.condition.clone());
                for (input, value) in [
                    (&mut cell.witness, &choice.near),
                    (&mut cell.edge, &choice.far),
                    (&mut cell.longest, &choice.longest),
                ] {
                    let mut field = input;
                    for name in path {
                        field = &mut field[name];
                    }
                    *field = value.clone();
                }
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::Band;

    #[kani::proof]
    fn splitting_a_band_preserves_unique_membership() {
        let (start, end, cut, x): (i16, i16, i16, i16) = kani::any();
        kani::assume(start < end);
        let (left, right) = Band { start, end }.split(cut);
        let contains = |band: &Band<i16>| band.start <= x && x < band.end;
        assert!(left.start < left.end);
        assert!(right.as_ref().is_none_or(|b| b.start < b.end));
        let memberships =
            u8::from(contains(&left)) + u8::from(right.as_ref().is_some_and(contains));
        assert_eq!(memberships, u8::from(start <= x && x < end));
        kani::cover!(
            right.is_some() && x == cut,
            "cut point belongs to the right band"
        );
    }
}
