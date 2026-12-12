# Review a returns policy

The store wants to extend refunds for defective goods from 30 to **45 days
inclusive**. The customer must have a verified receipt. Ordinary purchases
keep their 14-day window. A registered gift can receive store credit through
day 14. Other gifts, missing proof and unverified receipts go to review.
Negative ages fail before the proof check.

Use the development build of `gwt` from this directory. Choose fresh output
paths for each run. The two inputs stand in for requests captured by a host.
The host owns the refund transaction and should act only on successful results.

```sh
gwt validate baseline.gwt
gwt validate candidate.gwt
gwt run candidate.gwt --request "assess return" --input day45.json
gwt capture baseline.gwt --request "assess return" --input day45.json > day45.case.json
gwt capture baseline.gwt --request "assess return" --input gift.json > gift.case.json
gwt corpus day45.case.json gift.case.json > cases.json
gwt policy-diff baseline.gwt candidate.gwt --request "assess return" \
  --change extend-refunds.change --html review.html --corpus cases.json \
  --witness 1:2 --scenario regression --text
gwt validate regression/captured_scenario_1.gwt
```

Open `review.html`. The one changed region covers days 31–45 for defective
goods with a verified receipt. The 50 regions come from five age bands,
two defect flags and five proof states. Only the day-45 capture changes.
The gift retains its credit. Inspect the executed returns and the generated
day-45 scenario before deciding whether to keep the new expectation.

The [change document](extend-refunds.change) compiles to the same expectation
as [expected.json](expected.json). Use `--expect expected.json` to run the JSON
version. See the [grammar and scope](../../docs/change-spec.md). To exercise the gate, copy the candidate, change the defective
deadline to 44 and run the comparison with that copy and fresh output paths.
The expectation fails, and the second witness is now day 44. Expand **Missing**
to see the expected day-45 refund. **Matched** covers days 31–44. Follow
**Inspect evidence** to see the actual rules for that interval, then compare
the day-45 capture below. Changing the deadline to 46 instead produces an
**Unexpected** refund on day 46. Approval of captured cases remains a
separate reviewer action.

See [policy comparison](../../docs/policy-diff.md) for scope and limits.
