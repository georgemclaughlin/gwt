mod expectations;
mod groups;
use gwt_core::{
    Corpus, MAX_CORPUS_BYTES, ProgramLimits, capture_request, compare_bounded_policies,
    compare_policies, compile_change_spec, compile_file, render_review_html, review_corpus,
    scenario_from_case,
};
use serde_json::{Value, json};
use std::{error::Error, fmt::Write, fs::OpenOptions, io::Write as _, path::Path};

pub(super) fn run(args: &[String]) -> Result<(bool, String), Box<dyn Error>> {
    let [baseline, candidate, flags @ ..] = args else {
        return Err("policy-diff requires two source files".into());
    };
    let text = flags.last().is_some_and(|v| v == "--text");
    let options = super::cli_options::paired(
        &flags[..flags.len() - usize::from(text)],
        |flag| {
            matches!(
                flag,
                "--request"
                    | "--domain"
                    | "--html"
                    | "--corpus"
                    | "--expect"
                    | "--change"
                    | "--witness"
                    | "--scenario"
            )
        },
        "unknown, duplicate or incomplete policy-diff option",
    )?;
    let request = *options
        .get("--request")
        .ok_or("policy-diff requires --request NAME")?;
    if options.contains_key("--corpus") && !options.contains_key("--html") {
        return Err("--corpus requires --html".into());
    }
    if options.contains_key("--witness") != options.contains_key("--scenario") {
        return Err("use --witness REGION:INPUT with --scenario NEW_DIRECTORY".into());
    }
    if options.contains_key("--change")
        && (options.contains_key("--expect") || options.contains_key("--domain"))
    {
        return Err(
            "--change requires full comparison and cannot be combined with --domain or --expect"
                .into(),
        );
    }
    let change = options
        .get("--change")
        .map(|path| super::read_bounded(path, 65536))
        .transpose()?;
    let domain = options
        .get("--domain")
        .map(|path| -> Result<Value, Box<dyn Error>> {
            Ok(serde_json::from_str(&super::read_bounded(path, 65536)?)?)
        })
        .transpose()?;
    let compile = |file: &str| {
        compile_file(Path::new(file), None).map_err(|mut d| {
            d.message = format!("{file}: {}", d.message);
            d
        })
    };
    let result = compile(baseline).and_then(|a| {
        let b = compile(candidate)?;
        let intent = change
            .as_deref()
            .map(|source| compile_change_spec(&a, request, source, options["--change"]))
            .transpose()?;
        match &domain {
            Some(spec) => compare_bounded_policies(&a, &b, request, spec),
            None => compare_policies(&a, &b, request),
        }
        .map(|report| (a, b, report, intent))
    });
    let (baseline, candidate, mut report, intent) = match result {
        Ok(pair) => pair,
        Err(d) if text => return Ok((false, d.to_string())),
        Err(d) => {
            return Ok((
                false,
                json!({"kind":if domain.is_some() {"gwt.bounded-policy-diff"} else {"gwt.policy-diff"},"schemaVersion":1,"ok":false,"diagnostic":d})
                    .to_string(),
            ));
        }
    };
    let mut passed = true;
    let mut review = None;
    let expected = if let Some(path) = options.get("--expect") {
        Some(serde_json::from_str(&super::read_bounded(
            path,
            8 * 1024 * 1024,
        )?)?)
    } else {
        intent
    };
    if let Some(expected) = expected {
        let changes: Vec<_> = report["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(
                |c| json!({"where":c["where"],"baseline":c["baseline"],"candidate":c["candidate"]}),
            )
            .collect();
        let mut observed = json!({"request":request,"changes":changes});
        if let Some(spec) = &domain {
            observed["domain"] = spec.clone();
        }
        passed = if options.contains_key("--change") {
            // Compare whole rows without renumbering the author's blocks in reviews.
            let rows = |doc: &Value| {
                let mut rows: Vec<_> = doc["changes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Value::to_string)
                    .collect();
                rows.sort_unstable();
                rows
            };
            expected["request"] == observed["request"] && rows(&expected) == rows(&observed)
        } else {
            expected == observed
        };
        report["matchesExpectation"] = json!(passed);
        if text || options.contains_key("--html") {
            review = Some(expectations::Review::new(expected, &observed));
        }
    }
    let generated = if let Some(index) = options.get("--witness") {
        let (region, input) = index.split_once(':').ok_or("expected REGION:INPUT")?;
        let number = |s: &str| {
            s.parse::<usize>()
                .ok()
                .and_then(|v| v.checked_sub(1))
                .ok_or("indices start at one")
        };
        let witness = report["changes"]
            .get(number(region)?)
            .and_then(|c| c.get("witnesses"))
            .ok_or("unknown region")?
            .get(number(input)?)
            .ok_or("unknown witness")?;
        let case = capture_request(&candidate, request, witness, ProgramLimits::default())?;
        Some(scenario_from_case(
            &case,
            &format!("observed policy change {region} input {input}"),
        )?)
    } else {
        None
    };
    let groups = if text || options.contains_key("--html") {
        groups::summarize(&report, &baseline, &candidate)
    } else {
        vec![]
    };
    if let Some(path) = options.get("--html") {
        let mut section = region_html(&report, &groups, review.as_ref(), change.as_deref());
        let html = if let Some(source) = options.get("--corpus") {
            section.push_str(
                "<h2>Captured cases</h2><p>Saved decisions apply only to the cases below.</p>",
            );
            let corpus = Corpus::from_json(&super::read_bounded(source, MAX_CORPUS_BYTES)?)?;
            let review = review_corpus(&corpus, &candidate)?;
            if !review.complete
                || review.cases.is_empty()
                || review.cases.iter().any(|row| {
                    row.request.as_deref() != Some(request)
                        || row.baseline_source.as_deref() != report["baseline"]["digest"].as_str()
                        || json!(row.captured_limits) != json!(ProgramLimits::default())
                })
            {
                return Err("combined report requires verified captures of this baseline and request under default limits".into());
            }
            let mut html = render_review_html(&review)?;
            let offset = html.find("<main>").ok_or("missing review content")? + "<main>".len();
            html.insert_str(offset, &section);
            html
        } else {
            format!(
                "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><meta http-equiv=Content-Security-Policy content=\"default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'\"><title>GWT policy comparison</title><style>{}</style><body><main>{section}</main></body></html>",
                include_str!("review/review.css")
            )
        };
        if html.len() > 256 * 1024 * 1024 {
            return Err("combined HTML exceeds 256 MiB".into());
        }
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(html.as_bytes())?;
    }
    if let Some(generated) = generated {
        super::write_generated_bundle(Path::new(options["--scenario"]), generated.source_bundle())?;
    }
    Ok((
        passed,
        if text {
            summary(&report, &groups, review.as_ref())
        } else {
            report.to_string()
        },
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn region_html(
    report: &Value,
    groups: &[groups::Group],
    review: Option<&expectations::Review>,
    change: Option<&str>,
) -> String {
    let scope = if report.get("domain").is_some() {
        "Bounded inputs only"
    } else {
        "All normalized inputs"
    };
    let mut out = format!(
        "<style>{}</style><section class=policy-summary><p class=eyebrow>{scope} · default limits</p><h2>{}</h2>",
        include_str!("policy_diff_cli/groups.css"),
        escape(&headline(report))
    );
    if let Some(domain) = report.get("domain") {
        write!(out,"<p class=scope>This comparison covers only the declared input combinations.</p><details class=meta><summary>Input domain</summary><pre>{}</pre></details>",escape(&serde_json::to_string_pretty(domain).unwrap())).unwrap();
    }
    if let Some(source) = change {
        write!(
            out,
            "<details class=meta><summary>Change specification</summary><pre>{}</pre></details>",
            escape(source)
        )
        .unwrap();
    }
    if let Some(review) = review {
        out.push_str(&review.render(report, true));
    }
    if groups.is_empty() {
        out.push_str("<p class=notice>Declared outputs and assertion rejections agree across the compared inputs.</p>");
    } else {
        out.push_str("<h3>What changed?</h3><p class=scope>Open a group to compare outcomes, trace the rules and copy replay inputs. Amounts show the smallest and largest observed differences.</p>");
        if report.get("domain").is_some() {
            out.push_str("<p class=scope>Field values are listed independently. List properties may refer to different items.</p>");
        }
    }
    for group in groups {
        write!(out,"<details class=policy-group><summary><span class=group-count>{}</span><strong>{}</strong>",count_label(report,group.indices.len()),escape(&group.title)).unwrap();
        if !group.facts.is_empty() {
            out.push_str("<span class=facts>");
            for fact in &group.facts {
                write!(out, "<span>{}</span>", escape(fact)).unwrap();
            }
            out.push_str("</span>");
        }
        out.push_str("</summary>");
        for &i in &group.indices {
            let c = &report["changes"][i];
            let number = i + 1;
            let badge = review
                .map(|r| format!("<span class=intent-badge>{}</span> ", r.badge(i)))
                .unwrap_or_default();
            let label = if report.get("domain").is_some() {
                "Input"
            } else {
                "Region"
            };
            write!(out,
                "<details class=policy-change id=change-{number}><summary>{badge}{label} {number} · {}</summary><div class=runs id=evidence-{number}>",
                escape(&condition(c))
            ).unwrap();
            for side in ["baseline", "candidate"] {
                write!(
                    out,
                    "<section class=run><h3>{side}</h3><pre>{}</pre>",
                    escape(&c[side].to_string())
                )
                .unwrap();
                for rule in c["rules"][side].as_array().unwrap() {
                    write!(out, "<pre class=source>{}</pre>", escape(&rule_text(rule))).unwrap();
                }
                out.push_str("</section>");
            }
            out.push_str("</div><h4>Replay inputs</h4>");
            for (j, witness) in c["witnesses"].as_array().unwrap().iter().enumerate() {
                write!(
                    out,
                    "<pre>{}:{}  {}</pre>",
                    i + 1,
                    j + 1,
                    escape(&witness.to_string())
                )
                .unwrap();
            }
            out.push_str("</details>");
        }
        out.push_str("</details>");
    }
    write!(out,"<details class=meta><summary>Compared source identities</summary><pre>{}\n{}</pre></details></section>",escape(&report["baseline"].to_string()),escape(&report["candidate"].to_string())).unwrap();
    out
}

fn headline(report: &Value) -> String {
    let mut out = format!(
        "{} — {} of {} {} changed",
        report["request"].as_str().unwrap(),
        report["changedRegions"],
        report["regionsCompared"],
        if report.get("domain").is_some() {
            "bounded inputs"
        } else {
            "regions"
        }
    );

    if let Some(matches) = report["matchesExpectation"].as_bool() {
        out.push_str(if matches {
            " · matches expectation"
        } else {
            " · EXPECTATION MISMATCH"
        });
    }
    out
}

fn condition(change: &Value) -> String {
    let conditions: Vec<_> = change["where"]
        .as_array()
        .unwrap()
        .iter()
        .map(|condition| {
            let field = condition["field"].as_str().unwrap();
            if let Some(flag) = condition.get("equals") {
                return format!("{field} = {flag}");
            }
            if condition.get("decimalAbove").is_some() {
                return match (
                    condition["decimalAbove"].as_str(),
                    condition["decimalBelow"].as_str(),
                ) {
                    (Some(lo), Some(hi)) => format!("{lo} < {field} < {hi}"),
                    (Some(lo), None) => format!("{field} > {lo}"),
                    (None, Some(hi)) => format!("{field} < {hi}"),
                    _ => format!("{field} (any decimal)"),
                };
            }
            match (condition["min"].as_str(), condition["max"].as_str()) {
                (Some(lo), Some(hi)) if lo == hi => format!("{field} = {lo}"),
                (Some(lo), Some(hi)) => format!("{lo} <= {field} <= {hi}"),
                (None, Some(hi)) => format!("{field} <= {hi}"),
                (Some(lo), None) => format!("{field} >= {lo}"),
                (None, None) => format!("{field} (any integer)"),
            }
        })
        .collect();

    if conditions.is_empty() {
        "All inputs".into()
    } else {
        conditions.join(" and ")
    }
}

fn rule_text(rule: &Value) -> String {
    let span = &rule["span"];
    let selected = match rule["operation"].as_str() {
        Some("branch" | "value branch" | "kind branch") => rule["value"]["selected"].as_bool(),
        Some("assert") => rule["value"].as_bool(),
        _ => None,
    };
    let suffix = match rule["operation"].as_str() {
        Some("collection item") => format!(
            " · item {} = {}",
            rule["value"]["index"], rule["value"]["value"]
        ),
        Some("collection selection") => format!(
            " · item {} selected = {}",
            rule["value"]["index"], rule["value"]["selected"]
        ),
        Some("rounded division") => format!(" -> {}", rule["value"]["result"]),
        _ => selected.map(|b| format!(" -> {b}")).unwrap_or_default(),
    };
    format!(
        "{}:{}  {}{}",
        span["file"].as_str().unwrap(),
        span["line"],
        rule["text"]
            .as_str()
            .unwrap_or_else(|| rule["operation"].as_str().unwrap()),
        suffix
    )
}

fn count_label(report: &Value, n: usize) -> String {
    let noun = if report.get("domain").is_some() {
        "input"
    } else {
        "region"
    };
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn summary(
    report: &Value,
    groups: &[groups::Group],
    review: Option<&expectations::Review>,
) -> String {
    let mut out = headline(report);
    if let Some(domain) = report.get("domain") {
        write!(out, "\nOnly within domain {domain}").unwrap();
    }
    if let Some(review) = review {
        out.push_str(&review.render(report, false));
    }
    if !groups.is_empty() {
        out.push_str("\n\nChanges by outcome");
        for group in groups {
            write!(
                out,
                "\n  {} · {}",
                count_label(report, group.indices.len()),
                group.title
            )
            .unwrap();
            if !group.facts.is_empty() {
                write!(out, "\n    Observed fields · {}", group.facts.join(" · ")).unwrap();
            }
        }
    }
    for (i, change) in report["changes"].as_array().unwrap().iter().enumerate() {
        write!(out, "\n\nChange {} · {}", i + 1, condition(change)).unwrap();
        for side in ["baseline", "candidate"] {
            write!(out, "\n  {side}  {}", change[side]).unwrap();
            for rule in change["rules"][side].as_array().unwrap() {
                write!(out, "\n    {}", rule_text(rule)).unwrap();
            }
        }
        for input in change["witnesses"].as_array().unwrap() {
            write!(out, "\n  witness  {input}").unwrap();
        }
    }
    out
}
