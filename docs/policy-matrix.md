# Policy comparison coverage

Generated with `python tools/policy_matrix.py --gwt gwt --write`.
See [comparison scope](policy-diff.md) for the meaning of a completed comparison.

## Catalog

7 of 33 request occurrences completed self-comparison across 32 catalog entries. This measures supported constructs. It does not test whether a proposed change is correct. Each diagnostic shows the first blocker.

| Source | Request | Result |
| --- | --- | --- |
| [examples/inventory_allocation_spike/native_scenarios.gwt](../examples/inventory_allocation_spike/native_scenarios.gwt) | fulfill order | unsupported · baseline: unsupported input order.items (list&lt;record { quantity: decimal, sku: text }&gt;) |
| [examples/language_tour/native_request.gwt](../examples/language_tour/native_request.gwt) | review expense report | unsupported · baseline: unsupported input report.employee (text) |
| [examples/loan_underwriting/native_rules.gwt](../examples/loan_underwriting/native_rules.gwt) | underwrite loan | unsupported · baseline: unsupported input application.collections (list&lt;decimal&gt;) |
| [examples/minilang_spec/native_scenarios.gwt](../examples/minilang_spec/native_scenarios.gwt) | run mini source | unsupported · baseline: unsupported input source.name (text) |
| [examples/native_branch_proofs/rules.gwt](../examples/native_branch_proofs/rules.gwt) | authorize collection | unsupported · baseline: unsupported input facts.proof.message (text) |
| [examples/native_commerce/baseline.gwt](../examples/native_commerce/baseline.gwt) | assess return | 0 changed / 40 regions |
| [examples/native_commerce/candidate.gwt](../examples/native_commerce/candidate.gwt) | assess return | 0 changed / 40 regions |
| [examples/native_delivery/revised.gwt](../examples/native_delivery/revised.gwt) | quote delivery | 0 changed / 8 regions |
| [examples/native_delivery/rules.gwt](../examples/native_delivery/rules.gwt) | quote delivery | 0 changed / 8 regions |
| [examples/native_early_returns/rules.gwt](../examples/native_early_returns/rules.gwt) | assess exchange | unsupported · baseline: unsupported input facts.proof.reference (text) |
| [examples/native_expected_failures/rules.gwt](../examples/native_expected_failures/rules.gwt) | reserve stock | unsupported · baseline: returning input-dependent values directly is unsupported |
| [examples/native_filter_proofs/rules.gwt](../examples/native_filter_proofs/rules.gwt) | prepare pickups | unsupported · baseline: unsupported input queue.parcels (list&lt;record { label: text, prepared: boolean, route: optional&lt;one of { counter: { code: text, ready: boolean }, courier: { tracking: text } }&gt; }&gt;) |
| [examples/native_finite_codes/rules.gwt](../examples/native_finite_codes/rules.gwt) | review receipt | 0 changed / 9 regions |
| [examples/native_kind_conditions/rules.gwt](../examples/native_kind_conditions/rules.gwt) | review contact | unsupported · baseline: unsupported input facts.contact.address (text) |
| [examples/native_kind_contracts/rules.gwt](../examples/native_kind_contracts/rules.gwt) | evaluate expression | unsupported · baseline: unsupported input expression.else_text (text) |
| [examples/native_kind_dispatch/rules.gwt](../examples/native_kind_dispatch/rules.gwt) | route delivery | unsupported · baseline: unsupported input destination.address (text) |
| [examples/native_lookup/rules.gwt](../examples/native_lookup/rules.gwt) | preview stock count | unsupported · baseline: unsupported input inventory.items (list&lt;record { available: integer, sku: text }&gt;) |
| [examples/native_lookup/rules.gwt](../examples/native_lookup/rules.gwt) | record stock count | unsupported · baseline: unsupported input inventory.items (list&lt;record { available: integer, sku: text }&gt;) |
| [examples/native_lookup/rules.gwt](../examples/native_lookup/rules.gwt) | retain stock selection | unsupported · baseline: unsupported input inventory.items (list&lt;record { available: integer, sku: text }&gt;) |
| [examples/native_one_of/rules.gwt](../examples/native_one_of/rules.gwt) | plan contact | unsupported · baseline: unsupported input contact.address (text) |
| [examples/native_presence/rules.gwt](../examples/native_presence/rules.gwt) | review reimbursement | unsupported · baseline: unsupported input facts.receipt.reference (text) |
| [examples/native_print_expectations/rules.gwt](../examples/native_print_expectations/rules.gwt) | print receipt | unsupported · baseline: unsupported input parcel.label (text) |
| [examples/native_require/rules.gwt](../examples/native_require/rules.gwt) | prepare transfer | unsupported · baseline: unsupported input facts.method.account (text) |
| [examples/native_reservation/rules.gwt](../examples/native_reservation/rules.gwt) | reserve order | unsupported · baseline: unsupported input order.lines (list&lt;record { quantity: integer, sku: text }&gt;) |
| [examples/native_return_values/rules.gwt](../examples/native_return_values/rules.gwt) | quote order | unsupported · baseline: expected a region-constant value or numeric input compared with a literal threshold |
| [examples/native_return_values/volume.gwt](../examples/native_return_values/volume.gwt) | quote order | unsupported · baseline: expected a region-constant value or numeric input compared with a literal threshold |
| [examples/native_review_walkthrough/candidate.gwt](../examples/native_review_walkthrough/candidate.gwt) | quote delivery | 0 changed / 8 regions |
| [examples/native_rounded_division/rules.gwt](../examples/native_rounded_division/rules.gwt) | quote unit price | unsupported · baseline: expected constant assignments to local/output state, assertions, decisions, or behavior calls |
| [examples/native_setup_tables/rules.gwt](../examples/native_setup_tables/rules.gwt) | summarize receipt | unsupported · baseline: unsupported input receipt.lines (list&lt;record { quantity: integer, sku: text }&gt;) |
| [examples/native_value_arguments/rules.gwt](../examples/native_value_arguments/rules.gwt) | quote basket | unsupported · baseline: expected alias or literal call arguments |
| [examples/native_value_dispatch/rules.gwt](../examples/native_value_dispatch/rules.gwt) | review delivery | 0 changed / 24 regions |
| [examples/native_weighted_allocation/rules.gwt](../examples/native_weighted_allocation/rules.gwt) | allocate budget | unsupported · baseline: unsupported input budget.recipients (list&lt;record { eligible: boolean, label: text, weight: integer }&gt;) |
| [examples/order_fulfillment/native_request.gwt](../examples/order_fulfillment/native_request.gwt) | fulfill order | unsupported · baseline: unsupported input order.items (list&lt;record { quantity: decimal, sku: text }&gt;) |

## Review fixtures

Each candidate is compared with its sibling `baseline.gwt`. These are automated checks of the study materials. No participant outcomes are measured.

| Source | Request | Result |
| --- | --- | --- |
| [evaluations/human_review/fixtures/delivery/correct.gwt](../evaluations/human_review/fixtures/delivery/correct.gwt) | assess | 2 changed / 6 regions |
| [evaluations/human_review/fixtures/delivery/faulty.gwt](../evaluations/human_review/fixtures/delivery/faulty.gwt) | assess | 3 changed / 6 regions |
| [evaluations/human_review/fixtures/expenses/correct.gwt](../evaluations/human_review/fixtures/expenses/correct.gwt) | assess | unsupported · baseline: unsupported input facts.lines (list&lt;record { amount: integer, reimbursable: boolean }&gt;) |
| [evaluations/human_review/fixtures/expenses/faulty.gwt](../evaluations/human_review/fixtures/expenses/faulty.gwt) | assess | unsupported · baseline: unsupported input facts.lines (list&lt;record { amount: integer, reimbursable: boolean }&gt;) |
| [evaluations/human_review/fixtures/inventory/correct.gwt](../evaluations/human_review/fixtures/inventory/correct.gwt) | assess | unsupported · baseline: expected a region-constant value or numeric input compared with a literal threshold |
| [evaluations/human_review/fixtures/inventory/faulty.gwt](../evaluations/human_review/fixtures/inventory/faulty.gwt) | assess | unsupported · baseline: expected a region-constant value or numeric input compared with a literal threshold |
| [evaluations/human_review/fixtures/refund/correct.gwt](../evaluations/human_review/fixtures/refund/correct.gwt) | assess | 1 changed / 16 regions |
| [evaluations/human_review/fixtures/refund/faulty.gwt](../evaluations/human_review/fixtures/refund/faulty.gwt) | assess | 1 changed / 16 regions |

## Bounded comparisons

These checks enumerate only the linked [domains](../examples/policy_domains/README.md). They do not count toward full coverage. A source compared with itself checks execution over its domain.

| Domain | Baseline | Candidate | Changed / inputs |
| --- | --- | --- | --- |
| [pricing](../examples/policy_domains/pricing.json) | [examples/native_return_values/rules.gwt](../examples/native_return_values/rules.gwt) | [examples/native_return_values/volume.gwt](../examples/native_return_values/volume.gwt) | 12 / 88 |
| [rounding](../examples/policy_domains/rounding.json) | [examples/native_rounded_division/rules.gwt](../examples/native_rounded_division/rules.gwt) | [examples/native_rounded_division/rules.gwt](../examples/native_rounded_division/rules.gwt) | 0 / 21 |
| [allocation](../examples/policy_domains/allocation.json) | [examples/native_weighted_allocation/rules.gwt](../examples/native_weighted_allocation/rules.gwt) | [examples/native_weighted_allocation/rules.gwt](../examples/native_weighted_allocation/rules.gwt) | 0 / 39 |
| [reservation](../examples/policy_domains/reservation.json) | [examples/native_reservation/rules.gwt](../examples/native_reservation/rules.gwt) | [examples/native_reservation/rules.gwt](../examples/native_reservation/rules.gwt) | 0 / 84 |
| [inventory](../examples/policy_domains/inventory.json) | [evaluations/human_review/fixtures/inventory/baseline.gwt](../evaluations/human_review/fixtures/inventory/baseline.gwt) | [evaluations/human_review/fixtures/inventory/correct.gwt](../evaluations/human_review/fixtures/inventory/correct.gwt) | 10 / 25 |
| [inventory](../examples/policy_domains/inventory.json) | [evaluations/human_review/fixtures/inventory/baseline.gwt](../evaluations/human_review/fixtures/inventory/baseline.gwt) | [evaluations/human_review/fixtures/inventory/faulty.gwt](../evaluations/human_review/fixtures/inventory/faulty.gwt) | 15 / 25 |
| [expenses](../examples/policy_domains/expenses.json) | [evaluations/human_review/fixtures/expenses/baseline.gwt](../evaluations/human_review/fixtures/expenses/baseline.gwt) | [evaluations/human_review/fixtures/expenses/correct.gwt](../evaluations/human_review/fixtures/expenses/correct.gwt) | 10 / 43 |
| [expenses](../examples/policy_domains/expenses.json) | [evaluations/human_review/fixtures/expenses/baseline.gwt](../evaluations/human_review/fixtures/expenses/baseline.gwt) | [evaluations/human_review/fixtures/expenses/faulty.gwt](../evaluations/human_review/fixtures/expenses/faulty.gwt) | 28 / 43 |
