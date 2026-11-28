# Does `expr {1e308 * 10}` raise or give `Inf`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 14
- **Waiting on it:** the constant folder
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM, cli, iApp, iCall | Error `floating-point value too large to represent`. | [expr-double-overflow](../../tcl/bigip-bq-expr-double-overflow.md) · [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md) |
| 2026-11-28 | tclsh 8.5.13 | on-box tclsh | `Inf`. | [format-clock-expr-tclsh85](../../tcl/bigip-bq-format-clock-expr-tclsh85.md) |

All evidence files for this question:

- [expr-double-overflow](../../tcl/bigip-bq-expr-double-overflow.md)
- [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md)
- [format-clock-expr-tclsh85](../../tcl/bigip-bq-format-clock-expr-tclsh85.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 14:

```markdown
14. **Double overflow.** tclsh 8.4.20 raises `floating-point value too large
    to represent` for `expr {1e308 * 10}`, so the fold leaves it as written
    under the F5 profiles. Run `catch {expr {1e308 * 10}} r; log local0. $r`;
    if TMM prints `Inf`, the F5 profile widens like Tcl 8.5 and the fold may
    take it.
```


## What the answers mean

F5 keeps the 8.4 behaviour; the fold must leave it.

## Still open

17.1.x, 17.5.x.
