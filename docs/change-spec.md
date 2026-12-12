# Describe a permitted policy change

A change document lets a reviewer state the desired outcome before anyone
edits the policy. This experimental development feature uses a separate
`.change` file. The two `.gwt` programs remain independently executable.

## Extend the refund deadline

The store wants defective goods with verified receipts to qualify for a refund
through day 45. The current deadline is day 30. Write the difference between
the policies, including the original decision, in
[extend-refunds.change](../examples/native_commerce/extend-refunds.change).

```gwt
CHANGE extend defective goods refund deadline
REQUEST assess return

GIVEN facts.defective is true
AND facts.proof.kind == "receipt"
AND facts.proof.verified is true
AND facts.days > 30
AND facts.days <= 45

THEN decision changes from "deny" to "refund"
PRESERVE OTHERWISE
```

Run from the checkout with a development build of `gwt` and a fresh report path.

```sh
gwt policy-diff examples/native_commerce/baseline.gwt examples/native_commerce/candidate.gwt \
  --request "assess return" --change examples/native_commerce/extend-refunds.change \
  --html refund-review.html --text
```

The command checks 50 regions. Exactly one matches the document. Lower the
candidate deadline to 44 in a copy and the command exits unsuccessfully.
**Missing** shows day 45. Raise it to 46 instead and **Unexpected** shows
day 46. Expand **Change specification** in the HTML report to inspect the
submitted source. The [returns walkthrough](../examples/native_commerce/README.md)
adds captured cases and a generated scenario.

## Change two delivery fees

The [revised policy](../examples/native_delivery/revised.gwt) extends the
lowest fee to 1,500 grams and reduces the next fee by one. In
[reprice.change](../examples/native_delivery/reprice.change), each block
also requires the parcel to keep its standard delivery status.

```gwt
CHANGE revise nonmember delivery fees
REQUEST quote delivery

GIVEN parcel.member is false
AND parcel.weight_grams > 1000
AND parcel.weight_grams <= 1500
THEN quote.fee changes from 9 to 5
AND quote.status stays "standard"

GIVEN parcel.member is false
AND parcel.weight_grams > 1500
AND parcel.weight_grams <= 5000
THEN quote.fee changes from 9 to 8
AND quote.status stays "standard"

PRESERVE OTHERWISE
```

```sh
gwt policy-diff examples/native_delivery/rules.gwt examples/native_delivery/revised.gwt \
  --request "quote delivery" --change examples/native_delivery/reprice.change \
  --html fees.html --text
```

Expect two matches across ten regions. The other eight include member rates,
manual handling above 5,000 grams and rejection of nonpositive weights.
Changing the candidate threshold to 1,501 fails the check even though both
desired fees still occur.

## Document grammar

Each clause occupies one unindented line. Use the shown case and spaces.
Blank lines and trailing whitespace are ignored. Names are case-sensitive.

```ebnf
document   = "CHANGE " title, "REQUEST " request-name,
             block, { block }, "PRESERVE OTHERWISE" ;
block      = "GIVEN " constraint, { "AND " constraint },
             "THEN " effect, { "AND " effect } ;
effect     = path " changes from " literal " to " literal
           | path " stays " literal ;
constraint = path " is " boolean | path " == " literal
           | path (" > " | " >= " | " < " | " <= ") integer ;
path       = name, { ".", name } ;
```

A title is nonempty descriptive text. The request must match `--request`.
Use GWT Boolean, integer, decimal or quoted text literals. The compiler checks
the baseline request and normalizes the declared values using native types.
Calculations and calls are excluded. The document is limited to 64 KiB.

- Describe one region per block. Blocks may appear in any order and must
  be disjoint, including at shared endpoints. Give each active scalar input one equality or an
  integer interval. Conditions may appear in any order. A strict integer
  bound is converted to the adjacent inclusive bound using exact arithmetic.
  Repeated, conflicting or empty bounds fail.
- For an optional record, constraints on its fields require a present value.
  For a one-of record, select its `kind` and specify only that payload.
  Missing fields, inactive fields and unknown values fail. This prototype
  cannot select absence or express a wildcard.
- Name every scalar output or field of an ordinary record exactly once per
  block. Use dotted paths for nested records. Use `stays` for unchanged
  fields. At least one value must change, and both values must satisfy the
  baseline output type.
- `PRESERVE OTHERWISE` is mandatory. Only the declared transitions
  are permitted. Other normalized inputs must retain their declared
  outputs or assertion rejection. Intermediate state, source locations and
  traces may change. Ordinary [full comparison limits](policy-diff.md#full-comparison-support-and-limits)
  still apply.

## Compatibility and conservative failures

The Rust function `compile_change_spec` compiles this document to the same
expectation as [expected.json](../examples/native_commerce/expected.json).
The CLI accepts either `--change` or `--expect`. Bounded comparisons require
the explicit JSON domain and expectation format. A syntactically invalid
document or unsupported policy cannot pass. A completed comparison with a
different change set returns `matchesExpectation: false` and a failing exit
status. Human approval is separate.

The comparison uses the exact partition check. Extra thresholds can
split an intended region into several rows and fail the check even when the
displayed outcomes agree. The [expectation summary](policy-diff.md#compare-expected-and-observed-changes)
explains supported splits. Retain JSON for rejections or bounded
domains. JSON expectation arrays still require exact order. No existing case, review, or decision format
changes. Regenerate or explicitly migrate captures when engine identity changes.
