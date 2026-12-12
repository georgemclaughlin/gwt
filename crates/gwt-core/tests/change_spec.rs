use gwt_core::{compile_change_spec, compile_program};
use serde_json::{Value, json};
use std::{fs, process::Command};

const BASELINE: &str = include_str!("../../../examples/native_commerce/baseline.gwt");
const CANDIDATE: &str = include_str!("../../../examples/native_commerce/candidate.gwt");
const CHANGE: &str = include_str!("../../../examples/native_commerce/extend-refunds.change");
const EXPECTED: &str = include_str!("../../../examples/native_commerce/expected.json");
const REQUEST: &str = "assess return";

#[test]
fn independent_document_lowers_to_the_existing_checked_expectation() {
    let baseline = compile_program(BASELINE, "baseline.gwt").unwrap();
    let expected: Value = serde_json::from_str(EXPECTED).unwrap();
    for spec in [
        CHANGE.to_string(),
        CHANGE
            .replace("days > 30", "days >= 31")
            .replace("days <= 45", "days < 46")
            .replace('\n', "\r\n"),
    ] {
        assert_eq!(
            compile_change_spec(&baseline, REQUEST, &spec, "policy.change").unwrap(),
            expected
        );
    }
    let quoted = CHANGE.replace("\"deny\"", "\"sent to review\"");
    assert_eq!(
        compile_change_spec(&baseline, REQUEST, &quoted, "policy.change").unwrap()["changes"][0]["baseline"]
            ["output"]["decision"],
        "sent to review"
    );
}

#[test]
fn invalid_intent_is_rejected_before_comparison() {
    let baseline = compile_program(BASELINE, "baseline.gwt").unwrap();
    for (old, new) in [
        ("assess return", "assess Return"),
        ("facts.defective is true", "facts.defective is 1"),
        ("facts.defective is true", "facts.defective == \"true\""),
        (
            "facts.proof.kind == \"receipt\"",
            "facts.proof.kind == \"unknown\"",
        ),
        ("facts.proof.verified", "facts.proof.registered"),
        ("AND facts.proof.verified is true", ""),
        ("AND facts.days > 30", "AND facts.days > 45"),
        (
            "AND facts.days > 30",
            "AND facts.days > 30\nAND facts.days >= 31",
        ),
        ("days > 30", "days > 20 + 10"),
        ("THEN decision", "THEN status"),
        ("\"refund\"", "\"deny\""),
        ("\"refund\"", "1.5"),
        ("PRESERVE OTHERWISE", ""),
        ("PRESERVE OTHERWISE", "PRESERVE OTHERWISE\nPASS"),
    ] {
        let source = CHANGE.replace(old, new);
        let err = compile_change_spec(&baseline, REQUEST, &source, "policy.change").unwrap_err();
        assert_eq!(err.span.file, "policy.change");
        assert!(err.span.line > 1 && err.span.end <= source.len(), "{err:?}");
    }
    let source = CHANGE.replace("days > 30", "days > 20 + 10");
    let error = compile_change_spec(&baseline, REQUEST, &source, "policy.change").unwrap_err();
    assert_eq!(&source[error.span.start..error.span.end], "20 + 10");
}

#[test]
fn cli_preserves_the_json_gate_and_finds_both_deadline_errors() {
    let dir = std::env::temp_dir().join(format!("gwt-change-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    for (path, source) in [
        ("baseline.gwt", BASELINE),
        ("policy.change", CHANGE),
        ("expected.json", EXPECTED),
    ] {
        fs::write(dir.join(path), source).unwrap();
    }
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_gwt"))
            .current_dir(&dir)
            .args([
                "policy-diff",
                "baseline.gwt",
                "candidate.gwt",
                "--request",
                REQUEST,
            ])
            .args(extra)
            .output()
            .unwrap()
    };
    for (days, label) in [
        (44, "Missing · 1"),
        (45, "Matched · 1"),
        (46, "Unexpected · 1"),
    ] {
        fs::write(
            dir.join("candidate.gwt"),
            CANDIDATE.replace("<= 45", &format!("<= {days}")),
        )
        .unwrap();
        let page = format!("review-{days}.html");
        let result = run(&["--change", "policy.change", "--html", &page]);
        assert_eq!(result.status.success(), days == 45);
        assert_eq!(result.stdout, run(&["--expect", "expected.json"]).stdout);
        let json: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(json["matchesExpectation"], json!(days == 45));
        let html = fs::read_to_string(dir.join(page)).unwrap();
        assert!(html.contains(label));
        assert!(html.contains("AND facts.days &lt;= 45"));
    }
    for option in ["--domain", "--expect"] {
        assert!(
            !run(&["--change", "policy.change", option, "expected.json"])
                .status
                .success()
        );
    }
    fs::write(
        dir.join("policy.change"),
        CHANGE.replace("PRESERVE OTHERWISE", "PASS"),
    )
    .unwrap();
    let error = run(&["--change", "policy.change", "--html", "invalid.html"]);
    let json: Value = serde_json::from_slice(&error.stdout).unwrap();
    assert_eq!(json["diagnostic"]["code"], "change_spec");
    assert!(json.get("changedRegions").is_none());
    assert!(!dir.join("invalid.html").exists());
    fs::remove_dir_all(dir).unwrap();
}
