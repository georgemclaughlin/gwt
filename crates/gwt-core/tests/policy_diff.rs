use gwt_core::{CompiledProgram, ProgramLimits, compare_policies, compile_program};
use serde_json::{Value, json};
use std::{fmt::Write, process::Command};

const BASELINE: &str = include_str!("../../../examples/native_delivery/rules.gwt");
const CANDIDATE: &str = include_str!("../../../examples/native_review_walkthrough/candidate.gwt");
const REQUEST: &str = "quote delivery";

fn program(source: &str) -> CompiledProgram {
    compile_program(source, "rules.gwt").unwrap()
}

fn diff(baseline: &str, candidate: &str) -> Value {
    compare_policies(&program(baseline), &program(candidate), REQUEST).unwrap()
}

fn native(program: &CompiledProgram, input: &Value) -> Value {
    let run = program.run_request(REQUEST, input, ProgramLimits::default());
    match run.diagnostic {
        None => json!({"output":run.result.unwrap()}),
        Some(d) => json!({"rejection":d.code}),
    }
}

#[test]
fn walkthrough_reports_exact_bounds_and_replayable_witnesses() {
    let report = diff(BASELINE, CANDIDATE);
    assert_eq!(report["regionsCompared"], 10);
    assert_eq!(report["changedRegions"], 1);
    let change = &report["changes"][0];
    assert_eq!(
        change["where"],
        json!([
            {"field":"parcel.member","equals":false},
            {"field":"parcel.weight_grams","min":"1001","max":"1500"}
        ])
    );
    assert_eq!(change["baseline"]["output"]["quote"]["fee"], 9);
    assert_eq!(change["candidate"]["output"]["quote"]["fee"], 5);
    for (i, weight) in [1001, 1500].iter().enumerate() {
        let input = &change["witnesses"][i];
        assert_eq!(
            input,
            &json!({"parcel":{"member":false,"weight_grams":weight}})
        );
        assert_eq!(native(&program(BASELINE), input), change["baseline"]);
        assert_eq!(native(&program(CANDIDATE), input), change["candidate"]);
    }
}

#[test]
fn singleton_change_is_invisible_to_every_saved_example() {
    let mutant = CANDIDATE.replacen("    WHEN parcel.weight_grams <= 1500",
        "    WHEN parcel.weight_grams == 1237\n      set quote.fee to 99\n    WHEN parcel.weight_grams <= 1500", 1);
    let before = program(CANDIDATE);
    let after = program(&mutant);
    let cases: Value = serde_json::from_str(include_str!(
        "../../../examples/native_review_walkthrough/cases.json"
    ))
    .unwrap();
    for case in cases.as_array().unwrap() {
        assert_eq!(
            native(&before, &case["input"]),
            native(&after, &case["input"])
        );
    }
    let report = compare_policies(&before, &after, REQUEST).unwrap();
    assert_eq!(report["changedRegions"], 1);
    let change = &report["changes"][0];
    assert_eq!(
        change["where"][1],
        json!({"field":"parcel.weight_grams","min":"1237","max":"1237"})
    );
    let input = json!({"parcel":{"weight_grams":1237,"member":false}});
    assert_eq!(change["witnesses"], json!([input]));
    assert_eq!(change["candidate"], native(&after, &input));
    assert_eq!(change["candidate"]["output"]["quote"]["fee"], 99);
}

#[test]
fn rejection_boundary_and_equivalent_spelling() {
    let changed = CANDIDATE.replace(
        "REQUIRE parcel.weight_grams > 0",
        "REQUIRE 0 <= parcel.weight_grams",
    );
    let report = diff(CANDIDATE, &changed);
    assert_eq!(report["changedRegions"], 2);
    for change in report["changes"].as_array().unwrap() {
        assert_eq!(
            change["where"][1],
            json!({"field":"parcel.weight_grams","min":"0","max":"0"})
        );
        assert_eq!(change["baseline"], json!({"rejection":"assertion_failed"}));
        assert!(change["candidate"]["output"].is_object());
    }
    let equivalent = CANDIDATE.replace("parcel.weight_grams <= 1500", "1501 > parcel.weight_grams");
    assert_eq!(diff(CANDIDATE, &equivalent)["changes"], json!([]));
}

fn predicate_policy(condition: &str, fee: u8) -> String {
    format!(
        r"PROGRAM threshold

REQUEST quote delivery
  GIVEN x is integer
  GIVEN y is integer
  GIVEN fee is 0
  WHEN rate x and y into fee
  OUTPUT fee is integer

WHEN rate <x> and <y> into <fee>
  GIVEN x is integer
  AND y is integer
  AND fee is integer
  IF {condition}
    set fee to {fee}
"
    )
}

#[test]
fn comparisons_and_cartesian_products_match_native_execution() {
    for op in ["<", "<=", "==", "!=", ">=", ">"] {
        for condition in [
            format!("x {op} -2 and y >= 1"),
            format!("-2 {op} x and y >= 1"),
        ] {
            let a = program(&predicate_policy(&condition, 1));
            let b = program(&predicate_policy(&condition, 2));
            let report = compare_policies(&a, &b, REQUEST).unwrap();
            for x in -4..=2 {
                for y in -1..=3 {
                    let input = json!({"x":x,"y":y});
                    let matches: Vec<_> = report["changes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|change| {
                            change["where"].as_array().unwrap().iter().all(|c| {
                                let n = input[c["field"].as_str().unwrap()].as_i64().unwrap();
                                c["min"].as_str().is_none_or(|lo| n >= lo.parse().unwrap())
                                    && c["max"].as_str().is_none_or(|hi| n <= hi.parse().unwrap())
                            })
                        })
                        .collect();
                    let baseline = native(&a, &input);
                    let candidate = native(&b, &input);
                    assert_eq!(
                        matches.len(),
                        usize::from(baseline != candidate),
                        "{condition}, {input}"
                    );
                    if let [change] = matches[..] {
                        assert_eq!(change["baseline"], baseline);
                        assert_eq!(change["candidate"], candidate);
                    }
                }
            }
        }
    }
}

#[test]
fn largest_integer_is_a_replayable_singleton() {
    let max = "9".repeat(512);
    let policy = |fee| predicate_policy(&format!("x == {max}"), fee);
    let report = diff(&policy(1), &policy(2));
    assert_eq!(report["changedRegions"], 1);
    let change = &report["changes"][0];
    assert_eq!(
        change["where"][0],
        json!({"field":"x","min":max,"max":null})
    );
    assert_eq!(change["witnesses"][0]["x"].to_string(), max);
}

#[test]
fn refuses_unsupported_programs_and_excessive_partitions() {
    for source in [
        CANDIDATE.replace("set quote.fee to 5", "set quote.fee to parcel.weight_grams"),
        CANDIDATE.replace("set quote.fee to 5", "set parcel.weight_grams to 5"),
        CANDIDATE.replace(
            "parcel.weight_grams <= 1500",
            "parcel.weight_grams + 1 <= 1501",
        ),
        CANDIDATE.replace("  OUTPUT quote is Quote", "  OUTPUT parcel is Parcel"),
        predicate_policy("x == y", 1),
    ] {
        let compiled = program(&source);
        let err = compare_policies(&compiled, &compiled, REQUEST).unwrap_err();
        assert_eq!(err.code, "policy_diff_unsupported");
        assert!(err.span.line > 1);
    }
    let mut fields = String::new();
    for i in 0..11 {
        writeln!(fields, "  GIVEN flag{i} is boolean").unwrap();
    }
    let p = program(&format!(
        r"PROGRAM cap
REQUEST quote delivery
{fields}  GIVEN fee is 1
  WHEN unchanged
  OUTPUT fee is integer

WHEN unchanged
  PASS
"
    ));
    assert!(
        compare_policies(&p, &p, REQUEST)
            .unwrap_err()
            .message
            .contains("1024")
    );
}

#[test]
fn cli_reports_source_excerpts_and_returns_nonzero_for_unknown_request() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gwt"))
            .args([
                "policy-diff",
                "../../examples/native_delivery/rules.gwt",
                "../../examples/native_review_walkthrough/candidate.gwt",
                "--request",
            ])
            .args(args)
            .output()
            .unwrap()
    };
    let result = run(&[REQUEST, "--text"]);
    let report = String::from_utf8(result.stdout).unwrap();
    assert!(result.status.success(), "{report}");
    assert!(report.contains("1 of 10 regions changed"));
    assert!(report.contains("candidate.gwt:31  parcel.weight_grams <= 1500 -> true"));
    let result = run(&["missing"]);
    assert!(!result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["diagnostic"]["code"], "unknown_request");
    assert!(report.get("changedRegions").is_none());
}

#[test]
fn evidence_exhaustion_at_the_widest_input_is_inconclusive() {
    let mut source = String::from(
        r"PROGRAM limit
REQUEST quote
  GIVEN x is integer
  GIVEN fee is 0
  WHEN check x
  OUTPUT fee is integer
WHEN check <x>
  GIVEN x is integer
",
    );
    source.push_str(&"  REQUIRE x >= 0\n".repeat(1000));
    let p = program(&source);
    assert!(
        p.run_request("quote", &json!({"x":0}), ProgramLimits::default())
            .ok
    );
    let err = compare_policies(&p, &p, "quote").unwrap_err();
    assert_eq!(err.code, "policy_diff_inconclusive");
    assert!(err.message.contains("evidence_limit"));
}

#[test]
fn tracks_a_nested_input_alias_across_two_calls() {
    let policy = |comparison: &str| {
        format!(
            r"PROGRAM nested
RECORD Parcel
  info:
    grams: integer
REQUEST quote delivery
  GIVEN p is Parcel
  GIVEN fee is 0
  WHEN rate p into fee
  OUTPUT fee is integer
WHEN rate <parcel> into <amount>
  GIVEN parcel is Parcel
  AND amount is integer
  apply parcel.info.grams to amount
WHEN apply <weight> to <result>
  GIVEN weight is integer
  AND result is integer
  IF {comparison}
    set result to 5
"
        )
    };
    let report = diff(&policy("weight <= 1000"), &policy("1500 >= weight"));
    assert_eq!(report["changedRegions"], 1);
    let change = &report["changes"][0];
    assert_eq!(
        change["where"],
        json!([{"field":"p.info.grams","min":"1001","max":"1500"}])
    );
    assert_eq!(change["witnesses"][0], json!({"p":{"info":{"grams":1001}}}));
}

#[test]
fn different_input_contracts_return_a_diagnostic() {
    let original = predicate_policy("x < 1", 1);
    let modified = original.replacen(
        "GIVEN y is integer",
        "GIVEN extra is boolean\n  GIVEN y is integer",
        1,
    );
    let d = compare_policies(&program(&original), &program(&modified), REQUEST).unwrap_err();
    assert_eq!(d.code, "policy_diff_unsupported");
    assert!(d.message.contains("input contracts differ"));
}

#[test]
fn finite_dispatch_keeps_numeric_types_and_changes_only_retry_delays() {
    let src = include_str!("../../../examples/native_finite_codes/rules.gwt");
    let a = program(src);
    let b = program(&src.replace("10 * receipt", "20 * receipt"));
    let report = compare_policies(&a, &b, "review receipt").unwrap();
    assert_eq!(report["regionsCompared"], 9);
    assert_eq!(report["changedRegions"], 3);
    for change in report["changes"].as_array().unwrap() {
        let input = &change["witnesses"][0];
        let receipt = &input["receipt"];
        assert_eq!(receipt["code"], 20);
        assert_eq!(receipt["confirmed"], true);
        let delay = match receipt["retry_factor"].as_str().unwrap() {
            "0.5" => "10",
            "1" => "20",
            "2" => "40",
            other => panic!("{other}"),
        };
        assert_eq!(
            change["candidate"]["output"]["decision"]["delay_minutes"],
            delay
        );
        assert_eq!(
            b.run_request("review receipt", input, ProgramLimits::default())
                .result
                .unwrap(),
            change["candidate"]["output"]
        );
    }
    let revised=program(&src.replace("10 | 20 | 30","10 | 20 | 30 | 40").replace("    WHEN the value is 30","    WHEN the value is 40\n      set decision.action to \"manual\"\n    WHEN the value is 30"));
    assert!(compare_policies(&a, &revised, "review receipt").is_err());
}

#[test]
fn optional_variant_payloads_and_early_returns_are_disjoint() {
    let src = include_str!("../../../examples/native_commerce/baseline.gwt");
    let a = program(src);
    let b = program(include_str!(
        "../../../examples/native_commerce/candidate.gwt"
    ));
    let report = compare_policies(&a, &b, "assess return").unwrap();
    assert_eq!(report["regionsCompared"], 50);
    assert_eq!(report["changedRegions"], 1);
    let change = &report["changes"][0];
    assert_eq!(change["witnesses"][0]["facts"]["days"], 31);
    assert_eq!(change["witnesses"][1]["facts"]["days"], 45);
    for days in [-1, 0, 14, 15, 30, 31, 42, 45, 46] {
        for defective in [false, true] {
            for proof in [
                Value::Null,
                json!({"kind":"receipt","verified":true}),
                json!({"kind":"receipt","verified":false}),
                json!({"kind":"gift","registered":true}),
                json!({"kind":"gift","registered":false}),
            ] {
                let input = json!({"facts":{"days":days,"defective":defective,"proof":proof}});
                let run = |p: &CompiledProgram| {
                    p.run_request("assess return", &input, ProgramLimits::default())
                        .result
                };
                assert_eq!(
                    run(&a) != run(&b),
                    defective && proof["verified"] == true && (31..=45).contains(&days)
                );
            }
        }
    }
    let missing = program(&src.replacen("RETURN \"review\"", "RETURN \"missing\"", 1));
    let diff = compare_policies(&a, &missing, "assess return").unwrap();
    assert!(
        diff["changes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["witnesses"][0]["facts"]["proof"] == Value::Null)
    );
    assert_eq!(diff["changedRegions"], 6);
}

#[test]
fn exact_decimal_thresholds_distinguish_neighbors_and_replay() {
    for op in ["<", "<=", "==", "!=", ">=", ">"] {
        let source = |fee| {
            predicate_policy(&format!("-0.1 {op} x"), fee).replace("x is integer", "x is decimal")
        };
        let a = program(&source(1));
        let b = program(&source(2));
        let report = compare_policies(&a, &b, REQUEST).unwrap();
        assert_eq!(report["regionsCompared"], 3);
        for change in report["changes"].as_array().unwrap() {
            for input in change["witnesses"].as_array().unwrap() {
                assert_eq!(native(&a, input), change["baseline"]);
                assert_eq!(native(&b, input), change["candidate"]);
            }
        }
        for (x, position) in [
            ("-0.10000000000000000001", 0),
            ("-0.1", 1),
            ("-0.09999999999999999999", 2),
        ] {
            let input = json!({"x":x,"y":0});
            let changed = report["changes"].as_array().unwrap().iter().any(|c| {
                let cond = &c["where"][0];
                match position {
                    0 => cond["decimalBelow"] == "-0.1",
                    1 => cond["equals"] == "-0.1",
                    _ => cond["decimalAbove"] == "-0.1",
                }
            });
            assert_eq!(changed, native(&a, &input) != native(&b, &input));
        }
    }
}

#[test]
fn commerce_review_checks_intent_and_generates_replayable_scenario() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("gwt-commerce-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/native_commerce")
        .canonicalize()
        .unwrap();
    let file = |name: &str| sources.join(name).to_str().unwrap().to_owned();
    let invoke = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gwt"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap()
    };
    let run = |args: &[&str]| {
        let result = invoke(args);
        assert!(result.status.success(), "{:?}", result);
        result.stdout
    };
    let baseline = file("baseline.gwt");
    let candidate = file("candidate.gwt");
    let expected = file("expected.json");
    for name in ["day45", "gift"] {
        fs::write(
            dir.join(format!("{name}.case")),
            run(&[
                "capture",
                &baseline,
                "--request",
                "assess return",
                "--input",
                &file(&format!("{name}.json")),
            ]),
        )
        .unwrap();
    }
    fs::write(
        dir.join("cases.json"),
        run(&["corpus", "day45.case", "gift.case"]),
    )
    .unwrap();
    let compare = |a: &str, b: &str, extra: &[&str]| {
        let mut args = vec![
            "policy-diff",
            a,
            b,
            "--request",
            "assess return",
            "--expect",
            &expected,
        ];
        args.extend_from_slice(extra);
        invoke(&args)
    };
    let html = ["--corpus", "cases.json", "--html", "review.html"];
    let result = compare(
        &baseline,
        &candidate,
        &[&html[..], &["--witness", "1:2", "--scenario", "generated"]].concat(),
    );
    assert!(result.status.success(), "{result:?}");
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["matchesExpectation"], true);
    let page = fs::read_to_string(dir.join("review.html")).unwrap();
    assert!(page.contains("1 of 50 regions changed"));
    assert!(page.contains("2 / 2"));
    assert!(page.contains("31 &lt;= facts.days &lt;= 45"));
    assert!(page.contains("data-download-decisions"));
    assert!(page.contains("Matched · 1"));
    assert!(page.contains("Missing · 0"));
    assert!(page.contains("Unexpected · 0"));
    assert!(page.contains("href=\"#evidence-1\""));
    assert!(page.contains("id=evidence-1>"));
    run(&["validate", "generated/captured_scenario_1.gwt"]);
    assert!(!compare(&baseline, &candidate, &html).status.success());
    assert_eq!(fs::read_to_string(dir.join("review.html")).unwrap(), page);
    assert!(
        !compare(
            &candidate,
            &candidate,
            &["--corpus", "cases.json", "--html", "wrong.html"]
        )
        .status
        .success()
    );
    assert!(!dir.join("wrong.html").exists());
    assert!(
        !compare(
            &baseline,
            &candidate,
            &["--witness", "1:3", "--scenario", "bad"]
        )
        .status
        .success()
    );
    assert!(!dir.join("bad").exists());
    let short = fs::read_to_string(&candidate)
        .unwrap()
        .replace("<= 45", "<= 44");
    fs::write(dir.join("short.gwt"), short).unwrap();
    let short = compare(
        &baseline,
        "short.gwt",
        &["--html", "short.html", "--corpus", "cases.json", "--text"],
    );
    assert!(!short.status.success());
    let text = String::from_utf8(short.stdout).unwrap();
    assert!(text.contains("Missing · 1\n  facts.days = 45"));
    assert!(text.contains("Matched · 1\n  31 <= facts.days <= 44"));
    let short = fs::read_to_string(dir.join("short.html")).unwrap();
    assert!(short.contains("facts.days = 45 and facts.defective = true"));
    assert!(short.contains("data-result=Missing open"));
    assert!(short.contains("data-download-decisions"));
    let missing = compare(&baseline, &baseline, &["--html", "missing.html"]);
    assert!(!missing.status.success());
    let missing = fs::read_to_string(dir.join("missing.html")).unwrap();
    assert!(missing.contains("Missing · 1"));
    assert!(!missing.contains("Inspect evidence"));
    let faulty = fs::read_to_string(&candidate)
        .unwrap()
        .replace("<= 45", "<= 44")
        .replace("RETURN \"refund\"", "RETURN \"<script>fault</script>\"");
    fs::write(dir.join("faulty.gwt"), faulty).unwrap();
    let mismatch = compare(&baseline, "faulty.gwt", &["--html", "faulty.html"]);
    assert!(!mismatch.status.success());
    let diff: Value = serde_json::from_slice(&mismatch.stdout).unwrap();
    assert_eq!(diff["matchesExpectation"], false);
    let page = fs::read_to_string(dir.join("faulty.html")).unwrap();
    assert!(!page.contains("<script>fault"));
    assert!(page.contains("&lt;script&gt;fault"));
    assert!(page.contains("EXPECTATION MISMATCH"));
    fs::remove_dir_all(dir).unwrap();
}
