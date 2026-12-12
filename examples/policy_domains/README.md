# Review monetary and collection policies over bounded inputs

Use a development build of `gwt` from the repository root. These domains
describe specific questions. A successful run covers every generated request
within the file. It makes no claim about other inputs.

## Which orders receive the new discount?

The [existing policy](../native_return_values/rules.gwt) discounts all member
orders by 10%. The [proposal](../native_return_values/volume.gwt) raises that
discount to 15% for members ordering at least two units at a unit price of
20.00 or more. Totals retain exact fractions of a cent. The example leaves
settlement rounding to a separate policy.

```sh
gwt validate examples/native_return_values/volume.gwt
gwt policy-diff examples/native_return_values/rules.gwt examples/native_return_values/volume.gwt \
  --request "quote order" --domain examples/policy_domains/pricing.json \
  --html pricing.html --witness 1:1 --scenario pricing-regression --text
gwt validate pricing-regression/captured_scenario_1.gwt
```

[Pricing](pricing.json) covers eleven prices from 19.95 through 20.05 in
cent increments, four quantities from zero through three, and both membership
states. Of 88 orders, exactly 12 change. The first changed order contains two
20.00 units for a member, whose total falls from 36 to 34. The 22 zero-quantity
requests remain rejected. Expand the group for the 12 decreases, then Input 1
to inspect the source trail. The exact decreases range from 2 to 3.0075. Inspect
the generated scenario before adopting its expectation. Use fresh output paths.

## Does the review rule accidentally change the payout?

The [expense fixtures](../../evaluations/human_review/fixtures/expenses)
require review whenever any line exceeds the limit. Only reimbursable lines
at or under the limit count toward the total. Compare the correct and faulty
revisions directly to isolate the payout defect.

```sh
gwt policy-diff evaluations/human_review/fixtures/expenses/correct.gwt \
  evaluations/human_review/fixtures/expenses/faulty.gwt --request assess \
  --domain examples/policy_domains/expenses.json --html expenses.html --text
```

[Expenses](expenses.json) fixes the limit at 100. Each line combines 99,
100 or 101 with either reimbursement flag. The empty report, six single-line
reports and 36 ordered pairs give 43 requests. A single nonreimbursable
line of 99 changes the payout from zero to 99. The report includes the
zero-based list index and the branch decisions for each line.

To review the complete proposal, replace `correct.gwt` in the expense command
with `baseline.gwt` and choose a new HTML filename. Of 43 reports, 18 change
only the payout, six change only the status and four change both. Expand the
last group to see how two lines can trigger different effects in the same
report. See [how grouping works](../../docs/policy-diff.md#read-the-outcome-groups).

## Other domains

- [Rounding](rounding.json) checks signed midpoints and invalid unit counts.
- [Allocation](allocation.json) combines exact budgets with zero to two recipients.
- [Reservation](reservation.json) includes unavailable SKUs and repeated order lines.
- [Inventory](inventory.json) covers shortages, exact stock and excess stock.

The [matrix](../../docs/policy-matrix.md) separates these runs from comparisons
over the full request contract. The [domain reference](../../docs/policy-diff.md#bounded-inputs)
describes bounds, diagnostics and expectation checks.
