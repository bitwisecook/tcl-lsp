# Do constant integer expressions fold by the 8.4 rule (octal leading zero) in every F5 context?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 13
- **Waiting on it:** `optimiser_coverage::an_f5_unit_folds_a_constant_expression_as_tcl_8_4_does`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | `3 9 -8`. | [expr-constant-integers](../../tcl/bigip-bq-expr-constant-integers.md) · [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md) |

All evidence files for this question:

- [expr-constant-integers](../../tcl/bigip-bq-expr-constant-integers.md)
- [format-clock-expr-iapp](../../tcl/bigip-bq-format-clock-expr-iapp.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 13:

```markdown
13. **Constant integer expressions.** The optimiser folds a constant
    expression in an F5 unit (iRule, iApp implementation, tmsh script) by the
    8.4 rule: `expr {1 + 2}` is 3 and `expr {010 + 1}` is 9 (a leading zero
    reads as octal). Run
    `log local0. "[expr {1 + 2}] [expr {010 + 1}] [expr {-010}]"` in each of
    TMM, tmsh and an iApp implementation; anything other than `3 9 -8` means
    the fold must stop for that host
    (`optimiser_coverage::an_f5_unit_folds_a_constant_expression_as_tcl_8_4_does`).
```


## What the answers mean

The fold may stay.

## Still open

17.1.x, 17.5.x.
