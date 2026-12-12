//! Open intervals and singleton thresholds over normalized decimal request inputs.
use super::partition::Choice;
use crate::value::{MAX_DIGITS, decimal_text};
use num_bigint::BigInt;
use num_rational::BigRational as Number;
use num_traits::{Signed, Zero};
use serde_json::json;
use std::collections::BTreeSet;

// Request spellings have at most MAX_DIGITS digits, including the zero before
// the point. Moving toward zero across a power of ten frees a fractional digit.
fn next(x: &Number) -> Number {
    let mut integral = x.to_integer().abs();
    if x.is_negative() && x.is_integer() {
        integral -= 1;
    }
    let places = MAX_DIGITS - integral.to_string().len();
    x + Number::new(1.into(), BigInt::from(10).pow(places as u32))
}

fn previous(x: &Number) -> Number {
    -next(&-x)
}

fn text(x: &Number) -> String {
    decimal_text(x).expect("representable input")
}

pub(super) fn choices(field: &str, cuts: &BTreeSet<Number>) -> Vec<Choice> {
    let max = Number::from_integer(BigInt::from(10).pow(MAX_DIGITS as u32) - 1);
    let mut result = vec![];
    let mut lower = None;
    for upper in cuts.iter().map(Some).chain([None]) {
        let lo = lower.map_or_else(|| -&max, next);
        let hi = upper.map_or_else(|| max.clone(), previous);
        if lo <= hi {
            // Consecutive representable values include a full-width spelling
            // unless both are integers with no available fractional places.
            // Check both ends to cover the sign and changes of precision.
            let longest = [
                lo.clone(),
                next(&lo),
                previous(&Number::zero()),
                previous(&hi),
                hi.clone(),
            ]
            .iter()
            .filter(|n| **n >= lo && **n <= hi)
            .map(text)
            .max_by_key(String::len)
            .unwrap();
            let near = if lo <= Number::zero() && hi >= Number::zero() {
                "0".to_owned()
            } else if lower.is_none() {
                text(&hi)
            } else {
                text(&lo)
            };
            let far = if upper.is_none() {
                near.clone()
            } else {
                text(&hi)
            };
            result.push(Choice {
                condition: json!({"field":field,"decimalAbove":lower.map(text),"decimalBelow":upper.map(text)}),
                near:json!(near), far:json!(far), longest:json!(longest),
            });
        }
        if let Some(n) = upper {
            let v = json!(text(n));
            result.push(Choice {
                condition: json!({"field":field,"equals":v}),
                near: v.clone(),
                far: v.clone(),
                longest: v,
            });
        }
        lower = upper;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_neighbors_cross_powers_of_ten_and_zero() {
        for n in [-100, -10, -1, 0, 1, 10, 100] {
            let x = Number::from_integer(n.into());
            assert_eq!(previous(&next(&x)), x);
            assert_eq!(next(&previous(&x)), x);
            for y in [previous(&x), next(&x)] {
                assert_eq!(
                    text(&y).chars().filter(char::is_ascii_digit).count(),
                    MAX_DIGITS
                );
            }
        }
    }
}
