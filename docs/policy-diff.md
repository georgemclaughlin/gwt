# Compare the outcomes of two policies

Which parcels get a different quote after the low-fee limit moves from 1,000
to 1,500 grams? With a development build of GWT, run this from the checkout:

```sh
gwt policy-diff examples/native_delivery/rules.gwt \
  examples/native_review_walkthrough/candidate.gwt --request "quote delivery" --text
```

The report finds **one changed region out of ten**. Nonmembers weighing 1,001
through 1,500 grams inclusive pay 5 instead of 9. It shows the two fee-setting
lines, the branch decisions leading to each, and replayable request inputs for
both endpoints. All member quotes, manual handling above 5,000 grams and
rejections for nonpositive weights agree across the two revisions.

To try a change the nine saved requests miss, copy the candidate to
`mutant.gwt` and insert this arm immediately before `WHEN parcel.weight_grams <= 1500`
in the behavior's `DECIDE`:

```gwt
    WHEN parcel.weight_grams == 1237
      set quote.fee to 99
```

Compare the candidate with that copy. The only changed region is a nonmember
parcel weighing exactly 1,237 grams. Replay the witness with either revision:

```sh
gwt policy-diff examples/native_review_walkthrough/candidate.gwt mutant.gwt --request "quote delivery" --text
printf '%s\n' '{"parcel":{"member":false,"weight_grams":1237}}' > parcel-1237.json
gwt run mutant.gwt --request "quote delivery" --input parcel-1237.json
```

## Bounded inputs

For pricing calculations, rounded division, loops, list mutation and other
rules outside the full comparison subset, use `--domain FILE.json`. The
engine executes both programs on every generated input under default limits.
It never selects a bounded domain automatically. See the [pricing and expense
walkthrough](../examples/policy_domains/README.md).

For example, this domain covers all 21 combinations of seven totals and three
unit counts for the `quote unit price` request.

```json
{
  "fields": {
    "total": {"values": ["-10.15", "-10.05", "0", "10.04", "10.05", "10.06", "10.15"]},
    "units": {"values": [0, 2, 3]}
  }
}
```

Each node uses exactly one form.

| Form | Meaning |
| --- | --- |
| `{"fields":{"name": NODE, ...}}` | Cartesian product over every field of a record or request. Include optional fields explicitly. |
| `{"values":[...]}` | Nonempty alternatives accepted by the request type, including complete records, lists or null for an optional. Duplicates after normalization are errors. |
| `{"range":{"from":"19.95","through":"20.05","step":"0.01"}}` | Exact ascending decimal or integer sequence. Use strings for decimals and JSON integers for integer fields. Start at the lower bound and add the positive step while the value stays at or below the upper bound. |
| `{"items": NODE,"maxLength":2}` | Every ordered list of zero through two items, including repetitions. The maximum supported generated length is 32. |

Both revisions must have the same request input contract. The file is limited
to 64 KiB, with at most 16,384 normalized choice nodes, 1,024 combinations
per node and the usual request size and execution limits. Oversized domains
fail without sampling. An unexpected execution error makes the comparison
inconclusive. A normal assertion rejection remains a comparable outcome.

The Rust API is `compare_bounded_policies`. The CLI returns
`gwt.bounded-policy-diff` with the supplied `domain`. Each region is a single
normalized input. Each changed region contains one replay witness. A bounded
`--expect` file must include the identical `domain` alongside `request` and
`changes`, even for an empty changes list. Text and HTML show the bounds.
An optional captured corpus is reviewed independently and can include cases
outside them.

## Read the outcome groups

HTML and text reports group changes by the fields that changed together.
Numeric increases and decreases form separate groups when both revisions
declare the field numeric. The amounts are the smallest and largest absolute
differences observed in that group. Text and Boolean transitions retain their
exact values. Changed lists are grouped by the list field. Newly accepted and
newly rejected requests have their own groups.

In the offline report, expand a group, then a numbered change to see its two
outcomes, rule trails and replay inputs. The text report keeps the detailed
changes in their original order below the summary. The JSON report, expectation
checks and witness numbers are unchanged by grouping.

For bounded inputs, the summary lists values independently for fields present
in every input in the group. More than eight distinct values are shown as a
count. A list property appears only when every input contains at least one
item with that property. Different properties can refer to different items.
These observations describe the changed inputs. They do not establish a cause
or imply that every combination of the displayed values changed.

## Compare expected and observed changes

For disjoint regions with scalar or record outputs, use a [readable change document](change-spec.md)
with `--change FILE.change` instead of JSON. Both formats use the same exact check.

Combine `--expect` with `--html` or `--text` to reconcile the expected changes
with the comparison. Each row shows its conditions and the transition from
baseline to candidate. The offline report opens discrepancies first.

| Label | Meaning |
| --- | --- |
| Matched | The expected and observed transitions agree for these conditions. |
| Unexpected | The observed transition has no corresponding expectation. |
| Missing | The expected transition was absent. This row shows the requested outcome. |
| Unassessed | The expectation file has a different request, different domain or an invalid structure. |

A different candidate outcome for the same input can appear twice, once
as the missing expected transition and once as the unexpected observed one.
**Inspect evidence** links to the original numbered change. A missing change
has no observed change to replay. The expectation file remains available
inside the HTML for inspection.

When exactly one field has an integer interval and all other conditions and
outcomes match, the summary splits at the inclusive interval boundaries.
For example, an expected refund on days 31–45 and an observed refund on days
31–44 yield one matched part and one missing part on day 45. Counts describe
parts of changes, not the number of possible inputs. Other shapes, including
multiple integer intervals, decimal intervals and bounded lists, compare as
exact entries. The labels describe differences in those entries and do not
attempt a general set difference.

The exact expectation check still determines the exit status. If all parts
match but the order or partition boundaries differ, the report explains why
the check failed. The JSON report retains the original changes, witness
numbers and `matchesExpectation` result. Review decisions for captured cases
remain separate.

## Review a change offline

The [returns walkthrough](../examples/native_commerce/README.md) includes two
programs, two host requests and an independently written expected change.
Run it from its example directory with a development build.

- `--html NEW_REPORT.html` writes an offline report with changed regions, source
  trails, outcomes, numbered replay inputs and the two program identities.
- Add `--corpus CASES.json` to include the existing captured-case workbench.
  Every capture must verify against the same baseline source identity, request
  and default limits. Even renaming the baseline entry can change its identity.
  Use `gwt review` separately for incomplete or mixed corpora. Saved decisions
  and the workbench JSON download cover only the captured cases.
- `--witness 1:2 --scenario NEW_DIRECTORY` captures the candidate outcome on
  the second input of the first changed region and generates an executable
  regression bundle. Both indices start at one. Check the proposed expectation
  before adopting it. Generation uses the same limits as `scenario-from-case`.
- `--expect EXPECTED.json` checks an exact JSON object with `request` and
  `changes` for full comparisons. Each item contains only `where`, `baseline` and `candidate`, in
  report order. See [the example](../examples/native_commerce/expected.json).
  An empty changes list requires unchanged outcomes. This experimental check
  is sensitive to extra partitions, array order and field types. A mismatch
  exits unsuccessfully with `matchesExpectation: false` even though the
  comparison itself completed. It neither grants approval nor suppresses
  requested report or scenario output.

Place `--text` last when combining options. Existing HTML files and scenario
directories are protected from overwrite.

## What a full comparison establishes

For the selected request, both revisions must accept the same input contract.
The reviewer starts with every normalized input allowed by that contract.
It splits each Boolean into both values and each integer at every relevant
literal threshold in **either** revision. For example, `x <= 1500` introduces
a boundary at 1501, while `x == 1237` introduces boundaries at 1237 and 1238.
Taking all combinations of those intervals and flags partitions the input space.

Finite scalar domains are enumerated exactly. Optional values add a separate
absent case and variants include only the active payload. Each decimal
threshold forms its own singleton, with open intervals between thresholds.
The engine skips empty intervals using the nearest values representable under
the 512-digit request limit. It uses exact arithmetic throughout.

Within each region every accepted predicate gives the same decision and every
assignment supplies a fixed value. The reviewer runs the actual GWT engine
on a representative input to obtain each revision's declared output or
`assertion_failed` rejection. It also checks the input combining the widest
numeric spellings in the region, since longer values can consume more execution
evidence bytes. Other runtime failures make the comparison inconclusive.
A changed region can share its outcome with an adjacent region. The report keeps
the original boundaries so each witness and decision trail can be inspected.

The comparison covers declared output values and domain rejections under the
default engine limits. Intermediate state, trace equality, the identity of a
rejecting assertion, malformed host payloads, and user intent are outside that
claim. Use the [corpus review walkthrough](native-review-walkthrough.md) to
inspect captured executions and record human decisions.

## Full comparison support and limits

- Inputs can be Booleans, integers, decimals, finite literal contracts,
  nested records, optional fields and one-of records with supported payloads.
  Shared variant paths need compatible comparison domains. Unrestricted text
  and lists remain unsupported.
- Policies can test presence and kinds, compare unrestricted numeric inputs
  with literal thresholds, branch on values and kinds, return early and call
  behaviors. Integer thresholds use integer literals. Arithmetic and local
  writes are supported when their operands are constant within each region,
  including calculations over enumerated input values.
- Input mutation, direct publication of input bindings, calculations on
  unrestricted numeric values, loops and recursion remain unsupported. All
  reachable behavior bodies are checked, including arms that may never run.
- See the [generated coverage matrix](policy-matrix.md) for each catalog
  request and selected review fixtures. CI checks the matrix against the
  installed executable.
- Limits are 32 input fields, 1,024 regions, 4,096 expanded statements per
  revision, 64 nested behavior calls, and eight MiB of serialized changes.

Omit `--text` for JSON. Without `--expect`, a completed comparison exits
successfully even when outcomes changed. Use `changedRegions` for a change gate. Each entry in
`changes` contains field constraints, outcomes, request witnesses, and the
source-located rules executed for the first witness in each revision. Integer
bounds are inclusive decimal strings. Decimal intervals use exclusive
`decimalAbove` and `decimalBelow` bounds, with null extending to the domain
edge. Exact values use `equals` with their native JSON representation
(including decimal strings and null for absence). A null integer bound extends
to the corresponding GWT integer limit. An unsupported or inconclusive
comparison exits unsuccessfully and returns a diagnostic in place of a
change count.

## What Kani checks

Two Rust harnesses exercise the production boundary helpers. One checks that
splitting any nonempty half-open interval with signed 16-bit endpoints preserves
unique membership for every signed 16-bit probe. The other checks that each of
the six integer comparisons is constant between its cuts for all signed 8-bit
thresholds and input pairs, in either operand order. Native integration tests
exercise the full comparison, including 512-digit integers, aliases, rejections
and replay of reported witnesses. The Kani claims apply to the helpers and
integer widths stated here.
