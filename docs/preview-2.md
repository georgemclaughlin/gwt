# Preview 2 evaluation candidate

This local candidate adds policy comparison and readable change specifications
to the executable rules and captured-case review in [Preview 1](preview-1.md).
It uses the experimental native language and the existing 0.1.0 Rust package.
Identify a build by its commit, engine digest and archive checksum. No Preview 2
tag, publication, or supported platform expansion is implied.

## Try a policy review

Use the x86-64 Linux musl bundle for a standalone executable. Verify the
provided checksums, extract the archive and put its `bin` directory on PATH.
Check `gwt version` against the supplied qualification record. Run the
following from the extracted examples directory with a fresh report path.

```sh
gwt validate native_delivery/revised.gwt
gwt policy-diff native_delivery/rules.gwt native_delivery/revised.gwt \
  --request "quote delivery" --change native_delivery/reprice.change \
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
- The [release checklist](release-checklist.md) still requires a reviewed
  revision, hosted CI, distribution artifacts and publication approval.
  Human review sessions remain pending and external pilots deferred.
