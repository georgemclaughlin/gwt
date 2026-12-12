use gwt_core::{ProgramLimits, compare_bounded_policies, compare_policies, compile_program};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, process::Command};

const PRICING: &str = include_str!("../../../examples/native_return_values/rules.gwt");
const VOLUME: &str = include_str!("../../../examples/native_return_values/volume.gwt");
const EXPENSES: &str =
    include_str!("../../../evaluations/human_review/fixtures/expenses/baseline.gwt");
const CORRECT: &str =
    include_str!("../../../evaluations/human_review/fixtures/expenses/correct.gwt");
const FAULTY: &str = include_str!("../../../evaluations/human_review/fixtures/expenses/faulty.gwt");
const ROUNDING: &str = include_str!("../../../examples/native_rounded_division/rules.gwt");

fn domain(name: &str) -> Value {
    serde_json::from_str(
        &fs::read_to_string(format!("../../examples/policy_domains/{name}.json")).unwrap(),
    )
    .unwrap()
}

#[test]
fn exact_cent_steps_change_only_the_expected_member_orders() {
    let a = compile_program(PRICING, "a.gwt").unwrap();
    let b = compile_program(VOLUME, "b.gwt").unwrap();
    assert!(compare_policies(&a, &b, "quote order").is_err());
    let spec = domain("pricing");
    let report = compare_bounded_policies(&a, &b, "quote order", &spec).unwrap();
    assert_eq!(report["kind"], "gwt.bounded-policy-diff");
    assert_eq!(report["domain"], spec);
    assert_eq!(report["regionsCompared"], 88);
    assert_eq!(report["changedRegions"], 12);
    let mut expected = BTreeSet::new();
    for cents in 2000..=2005 {
        for quantity in 2..=3 {
            let price = if cents == 2000 {
                "20".to_owned()
            } else {
                format!("20.0{}", cents - 2000)
            };
            expected.insert((price, quantity));
        }
    }
    for change in report["changes"].as_array().unwrap() {
        let input = &change["witnesses"][0];
        let order = &input["order"];
        assert_eq!(order["member"], true);
        assert!(expected.remove(&(
            order["unit_price"].as_str().unwrap().to_owned(),
            order["quantity"].as_u64().unwrap()
        )));
        for (side, p) in [("baseline", &a), ("candidate", &b)] {
            assert_eq!(
                p.run_request("quote order", input, ProgramLimits::default())
                    .result
                    .unwrap(),
                change[side]["output"]
            );
        }
    }
    assert!(expected.is_empty());
    assert_eq!(
        report["changes"][0]["candidate"]["output"]["quote"]["total"],
        "34"
    );
}

#[test]
fn midpoint_change_includes_both_signs_and_preserves_rejections() {
    let a = compile_program(ROUNDING, "before.gwt").unwrap();
    let b = compile_program(
        &ROUNDING.replace("half_even", "half_away_from_zero"),
        "after.gwt",
    )
    .unwrap();
    let report = compare_bounded_policies(&a, &b, "quote unit price", &domain("rounding")).unwrap();
    assert_eq!(report["regionsCompared"], 21);
    assert_eq!(report["changedRegions"], 2);
    for (i, sign) in ["-", ""].iter().enumerate() {
        let change = &report["changes"][i];
        assert_eq!(
            change["witnesses"][0],
            json!({"total":format!("{sign}10.05"),"units":2})
        );
        assert_eq!(change["baseline"]["output"]["price"], format!("{sign}5.02"));
        assert_eq!(
            change["candidate"]["output"]["price"],
            format!("{sign}5.03")
        );
        assert!(
            change["rules"]["candidate"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["operation"] == "rounded division")
        );
    }
}

#[test]
fn ordered_lists_include_empty_repeated_and_reversed_lines() {
    let a = compile_program(EXPENSES, "a.gwt").unwrap();
    let choices: Vec<_> = [99, 100, 101]
        .into_iter()
        .flat_map(|amount| {
            [false, true].map(|reimbursable| json!({"amount":amount,"reimbursable":reimbursable}))
        })
        .collect();
    let mut inputs = vec![vec![]];
    for item in &choices {
        inputs.push(vec![item.clone()]);
        for other in &choices {
            inputs.push(vec![item.clone(), other.clone()]);
        }
    }
    for (src, count) in [(CORRECT, 10), (FAULTY, 28)] {
        let b = compile_program(src, "b.gwt").unwrap();
        let report = compare_bounded_policies(&a, &b, "assess", &domain("expenses")).unwrap();
        assert_eq!(report["regionsCompared"], 43);
        assert_eq!(report["changedRegions"], count);
        let changes = report["changes"].as_array().unwrap();
        for lines in &inputs {
            let facts = json!({"limit":100,"lines":lines});
            let input = json!({"facts":facts});
            let run = |p: &gwt_core::CompiledProgram| {
                p.run_request("assess", &input, ProgramLimits::default())
                    .result
                    .unwrap()
            };
            let (before, after) = (run(&a), run(&b));
            let matches: Vec<_> = changes
                .iter()
                .filter(|c| c["witnesses"][0] == input)
                .collect();
            assert_eq!(matches.len(), usize::from(before != after));
            if let [change] = matches[..] {
                assert_eq!(change["where"], json!([{"field":"facts","equals":facts}]));
                assert_eq!(change["baseline"]["output"], before);
                assert_eq!(change["candidate"]["output"], after);
                assert!(
                    change["rules"]["candidate"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["operation"] == "collection item")
                );
            }
        }
    }
    let b = compile_program(&EXPENSES.replace("total: 0", "total: 1"), "b.gwt").unwrap();
    let report = compare_bounded_policies(&a, &b, "assess", &domain("expenses")).unwrap();
    assert_eq!(report["changedRegions"], 43);
    assert_eq!(
        report["changes"][0]["witnesses"][0]["facts"]["lines"],
        json!([])
    );
}

#[test]
fn malformed_or_excessive_domains_and_execution_errors_never_return_partial_counts() {
    let p = compile_program(ROUNDING, "a.gwt").unwrap();
    for total in [
        json!({"values":[]}),
        json!({"values":["1.00",1]}),
        json!({"values":[0.1]}),
        json!({"values":["0"],"extra":false}),
        json!({"range":{"from":"0","through":"2","step":"0"}}),
        json!({"range":{"from":"0","through":"2","step":"-1"}}),
        json!({"range":{"from":"1","through":"0","step":"1"}}),
        json!({"range":{"from":"0","through":"1024","step":"1"}}),
    ] {
        let spec = json!({"fields":{"total":total,"units":{"values":[1]}}});
        assert_eq!(
            compare_bounded_policies(&p, &p, "quote unit price", &spec)
                .unwrap_err()
                .code,
            "policy_diff_domain"
        );
    }
    let p = compile_program(EXPENSES, "a.gwt").unwrap();
    for length in [4, 33, -1] {
        let mut spec = domain("expenses");
        spec["fields"]["facts"]["fields"]["lines"]["maxLength"] = json!(length);
        assert_eq!(
            compare_bounded_policies(&p, &p, "assess", &spec)
                .unwrap_err()
                .code,
            "policy_diff_domain"
        );
    }
    let p = compile_program(PRICING, "a.gwt").unwrap();
    let spec = json!({"values":[{"order":{"quantity":1,"member":false,"unit_price":"1"}},{"order":{"quantity":2,"member":true,"unit_price":"9".repeat(512)}}]});
    assert_eq!(
        compare_bounded_policies(&p, &p, "quote order", &spec)
            .unwrap_err()
            .code,
        "policy_diff_inconclusive"
    );
}

#[test]
fn cli_binds_expectations_to_domain_and_labels_offline_report() {
    let dir = std::env::temp_dir().join(format!("gwt-bounded-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("domain.json");
    let expected = dir.join("expected.json");
    let html = dir.join("bounded.html");
    let spec = domain("rounding");
    fs::write(&path, spec.to_string()).unwrap();
    fs::write(
        &expected,
        json!({"request":"quote unit price","domain":spec,"changes":[]}).to_string(),
    )
    .unwrap();
    let run = |extra: &[&str]| {
        let src = "../../examples/native_rounded_division/rules.gwt";
        Command::new(env!("CARGO_BIN_EXE_gwt"))
            .args([
                "policy-diff",
                src,
                src,
                "--request",
                "quote unit price",
                "--domain",
            ])
            .arg(&path)
            .arg("--expect")
            .arg(&expected)
            .args(extra)
            .output()
            .unwrap()
    };
    let output = run(&["--html", html.to_str().unwrap(), "--text"]);
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("0 of 21 bounded inputs changed")
    );
    let page = fs::read_to_string(&html).unwrap();
    assert!(page.contains("Bounded inputs only"));
    assert!(!page.contains("All normalized inputs"));
    let mut smaller = spec.clone();
    smaller["fields"]["units"]["values"] = json!([2]);
    fs::write(&path, smaller.to_string()).unwrap();
    let output = run(&[]);
    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["matchesExpectation"], false);
    assert_eq!(report["regionsCompared"], 7);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn grouped_summaries_keep_every_change_and_its_original_witness_number() {
    let dir = std::env::temp_dir().join(format!("gwt-groups-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let render = |a: &str, b: &str, request: &str, name: &str| {
        let html = dir.join(format!("{name}.html"));
        let out = Command::new(env!("CARGO_BIN_EXE_gwt"))
            .args(["policy-diff", a, b, "--request", request, "--domain"])
            .arg(format!("../../examples/policy_domains/{name}.json"))
            .arg("--html")
            .arg(&html)
            .arg("--text")
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        (
            String::from_utf8(out.stdout).unwrap(),
            fs::read_to_string(html).unwrap(),
        )
    };
    let (text, page) = render(
        "../../examples/native_return_values/rules.gwt",
        "../../examples/native_return_values/volume.gwt",
        "quote order",
        "pricing",
    );
    assert!(text.contains("12 inputs · quote.total decreased by 2 to 3.0075"));
    assert!(page.contains("order.member = true"));
    assert!(page.contains("order.quantity in {2, 3}"));
    assert_eq!(page.matches("class=policy-group>").count(), 1);
    assert_eq!(page.matches("class=policy-change ").count(), 12);
    let (text, page) = render(
        "../../evaluations/human_review/fixtures/expenses/baseline.gwt",
        "../../evaluations/human_review/fixtures/expenses/faulty.gwt",
        "assess",
        "expenses",
    );
    assert!(text.contains("18 inputs · decision.total increased by 99 to 200"));
    assert!(text.contains("6 inputs · decision.status \"approved\" → \"review\""));
    assert!(text.contains("4 inputs · decision.total increased by 99 to 100 · decision.status"));
    assert_eq!(page.matches("class=policy-group>").count(), 3);
    assert_eq!(
        page.matches("facts.lines has an item with reimbursable = false")
            .count(),
        3
    );
    assert_eq!(
        page.matches("facts.lines has an item with amount = 101")
            .count(),
        2
    );
    assert_eq!(page.matches("class=policy-change ").count(), 28);
    for n in 1..=28 {
        assert_eq!(page.matches(&format!("id=change-{n}>")).count(), 1);
        assert_eq!(page.matches(&format!("<pre>{n}:1  ")).count(), 1);
    }
    assert!(page.contains("baseline.gwt:26  FOR line in facts.lines"));
    fs::remove_dir_all(dir).unwrap();
}
