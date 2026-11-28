# TS-05: string lengths and maths per TMM

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 23
- **Waiting on it:** `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host`, `authored_functions_keep_independent_worker_random_and_precision_contexts`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | On every TMM: `string length "😀"` 4; built bytes F0 9F 98 80 → 4, C3 A9 → 2, both → 6; `abs(077)` 63. `sqrt` is an unknown math function (load error when literal, run-time error from a variable). | [ts05-lengths-and-maths](../../tcl/bigip-bq-ts05-lengths-and-maths.md) |

All evidence files for this question:

- [ts05-lengths-and-maths](../../tcl/bigip-bq-ts05-lengths-and-maths.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 23:

```markdown
23. **TS-05, string lengths and maths.** Tests: `measured_counted_lengths_keep_dynamic_bytes_and_literal_strings_separate_from_host`, `authored_functions_keep_independent_worker_random_and_precision_contexts`. Log `[string length "😀"]`, `[string length $x]` for the byte strings the test builds, `[expr {abs(077)}]`, `[expr {sqrt(2)}]` per TMM. Confirms: the counts and the doubles the tests assert (the static `4 4 8 3` row for the lengths), the same on every TMM.
```


## What the answers mean

Any test that asserts `sqrt(2)` in TMM is wrong for 21.1.

## Still open

Other releases.
