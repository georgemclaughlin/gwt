"""Measure policy-diff coverage using the installed executable."""
import argparse
from html import escape
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "docs/policy-matrix.md"


def measure(gwt):
    def invoke(*args):
        run = subprocess.run([gwt, *args], cwd=ROOT, text=True, capture_output=True,
                             timeout=60)
        if run.returncode not in (0, 1) or not run.stdout:
            raise RuntimeError((args, run.returncode, run.stderr))
        result = json.loads(run.stdout)
        if result["ok"] != (run.returncode == 0):
            raise RuntimeError((args, result))
        return result

    def compare(before, after):
        for request in invoke("inspect", before)["requests"]:
            name = request["name"]
            report = invoke("policy-diff", before, after, "--request", name)
            if report["ok"]:
                if before == after and report["changedRegions"]:
                    raise RuntimeError(f"self-comparison changed {before} {name}")
                result = f'{report["changedRegions"]} changed / {report["regionsCompared"]} regions'
            else:
                diagnostic = report["diagnostic"]
                if diagnostic["code"] not in ("policy_diff_unsupported", "policy_diff_inconclusive"):
                    raise RuntimeError(diagnostic)
                reason = escape(diagnostic["message"], quote=False).replace("|", "&#124;")
                result = f'{diagnostic["code"].removeprefix("policy_diff_")} · {reason}'
            yield report["ok"], f'| [{after}](../{after}) | {name} | {result} |'

    catalog = json.loads((ROOT / "examples/catalog.json").read_text())
    rows = [row for entry in catalog["entries"] for row in compare(entry["path"], entry["path"])]
    header = ["| Source | Request | Result |", "| --- | --- | --- |"]
    lines = ["# Policy comparison coverage", "",
             "Generated with `python tools/policy_matrix.py --gwt gwt --write`.",
             "See [comparison scope](policy-diff.md) for the meaning of a completed comparison.", "",
             "## Catalog", "",
             f"{sum(ok for ok, _ in rows)} of {len(rows)} request occurrences completed self-comparison "
             f"across {len(catalog['entries'])} catalog entries. This measures supported constructs. "
             "It does not test whether a proposed change is correct. Each diagnostic shows the first blocker.",
             "", *header, *(line for _, line in rows), "",
             "## Review fixtures", "",
             "Each candidate is compared with its sibling `baseline.gwt`. These are automated checks "
             "of the study materials. No participant outcomes are measured.", "", *header]
    for domain in ("delivery", "expenses", "inventory", "refund"):
        root = f"evaluations/human_review/fixtures/{domain}"
        for variant in ("correct", "faulty"):
            lines.extend(line for _, line in compare(f"{root}/baseline.gwt", f"{root}/{variant}.gwt"))
    lines.extend(["", "## Bounded comparisons", "",
                  "These checks enumerate only the linked [domains](../examples/policy_domains/README.md). "
                  "They do not count toward full coverage. A source compared with itself checks execution over its domain.",
                  "", "| Domain | Baseline | Candidate | Changed / inputs |", "| --- | --- | --- | --- |"])
    def bounded(domain, name, before, after):
        path = f"examples/policy_domains/{domain}.json"
        result = invoke("policy-diff", before, after, "--request", name, "--domain", path)
        if (not result["ok"] or result["kind"] != "gwt.bounded-policy-diff"
                or result["domain"] != json.loads((ROOT / path).read_text())
                or (before == after and result["changedRegions"])):
            raise RuntimeError((path, before, after, result.get("diagnostic")))
        lines.append(f'| [{domain}](../{path}) | [{before}](../{before}) | [{after}](../{after}) | '
                     f'{result["changedRegions"]} / {result["regionsCompared"]} |')

    bounded("pricing", "quote order", "examples/native_return_values/rules.gwt",
            "examples/native_return_values/volume.gwt")
    for domain, name, folder in (("rounding", "quote unit price", "native_rounded_division"),
                                 ("allocation", "allocate budget", "native_weighted_allocation"),
                                 ("reservation", "reserve order", "native_reservation")):
        source = f"examples/{folder}/rules.gwt"
        bounded(domain, name, source, source)
    for domain in ("inventory", "expenses"):
        root = f"evaluations/human_review/fixtures/{domain}"
        for variant in ("correct", "faulty"):
            bounded(domain, "assess", f"{root}/baseline.gwt", f"{root}/{variant}.gwt")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gwt", default="gwt")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    args = parser.parse_args()
    report = measure(args.gwt)
    if args.write:
        OUTPUT.write_text(report)
    elif args.check:
        if OUTPUT.read_text() != report:
            raise SystemExit("Stale policy matrix. Review and regenerate with --write.")
    else:
        print(report, end="")
