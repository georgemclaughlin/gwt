# Preview 2 evaluation candidate

The unpublished candidate adds policy comparison and readable change specifications
to the executable rules and captured-case review in [Preview 1](preview-1.md).
It uses the experimental native language and the existing 0.1.0 Rust package.
The frozen [source revision](https://github.com/georgemclaughlin/gwt/commit/c031a4a05ba25ef75fbb1c687c44213ac414b524)
passed [CI](https://github.com/georgemclaughlin/gwt/actions/runs/49011453573)
and both [distribution jobs](https://github.com/georgemclaughlin/gwt/actions/runs/49011833843).
The candidate contains 18 assets plus the release manifest and checksums.
The browser playground is separate from this revision.

Both downloaded binaries reproduced the three policy comparison reports byte
for byte and passed the Node host suite. The installed VS Code 1.149.0 extension
host passed with the static musl executable. The separate delivery example
archive demonstrates captured-case review with a different proposal.

## Try a policy review

Use the x86-64 Linux musl bundle for a standalone executable. Verify the
provided checksums, extract the archive and put its `bin` directory on PATH.
Check `gwt version` against the supplied qualification record. Run the
following from the extracted `policy-examples` directory in `policy-examples.zip`
with a fresh report path.

```sh
gwt validate revised.gwt
gwt policy-diff rules.gwt revised.gwt \
  --request "quote delivery" --change reprice.change \
  --html my-review.html --text
```

Open the report and check the two nonmember fee changes. Which weights receive
each fee? Does the policy still send heavy parcels for manual handling?
Try changing the threshold to 1,501 in a copy and repeat with a new report
path. The comparison should fail. For a second exercise, follow the
[refund deadline walkthrough](change-spec.md#extend-the-refund-deadline).

## Scope and remaining checks

- Full comparison covers a [limited subset](policy-diff.md#full-comparison-support-and-limits).
  Unsupported comparisons fail. Bounded results describe only the supplied
  inputs. An exact expectation can fail when extra thresholds split a region.
- Preserve captures and decisions with their original engines. Use the matching
  example archive for this build. Review migration results before adopting them.
- Use trusted local inputs and protect reports as source and input data.
  Resource limits do not isolate the process from the host.
- Local Linux tests do not establish compatibility across distributions.
  See the GNU qualification record for required glibc symbols.
- The [release checklist](release-checklist.md) still requires owner review
  and publication approval. No Preview 2 tag or public release has been created.
  Human review sessions remain pending and external pilots deferred.
