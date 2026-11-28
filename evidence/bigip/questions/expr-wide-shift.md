# What do `1 << 70` and related shifts give on the appliance?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 10
- **Waiting on it:** `tcl_expr_eval::tests::the_old_folder_stays_within_the_targets_tower`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `64 0 -64`; `1 << 63` → `-9223372036854775808`, `1 << 64` → `1`. | [expr-wide-shift](../../tcl/bigip-bq-expr-wide-shift.md) · [format-clock-expr-tmm](../../tcl/bigip-bq-format-clock-expr-tmm.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall | `64 0 -64`; `1 << 63` → `-2147483648`, `1 << 64` → `1`, `1 << 31` → `-2147483648`, `wide(1) << 40` → `integer value too large`. | [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md) |
| 2026-11-28 | tclsh 8.4.13 | on-box tclsh | `0 1 0`. | [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md) |

All evidence files for this question:

- [expr-wide-shift](../../tcl/bigip-bq-expr-wide-shift.md)
- [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md)
- [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md)
- [format-clock-expr-tmm](../../tcl/bigip-bq-format-clock-expr-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 10:

```markdown
10. **Wide shift in an iRule expression.** Not a naming question, filed here
    because the constant folder now answers it from the 8.4 rule: under
    `f5-irules`, `expr {1 << 70}` folds to 0, `expr {(1 << 70) == 0}` to 1 and
    `expr {-(1 << 70)}` to 0, which is what tclsh 8.4.20 prints
    (`tcl_expr_eval::tests::the_old_folder_stays_within_the_targets_tower`).
    Run `when RULE_INIT { log local0. "[expr {1 << 70}] [expr {(1 << 70) == 0}] [expr {-(1 << 70)}]" }`
    on TMM; anything other than `0 1 0` means the F5 profile needs its own
    arithmetic model.
```


## What the answers mean

F5 masks the shift count to the word size (64 in TMM, 32 in scriptd); stock 8.4 does not. The F5 profiles need their own arithmetic model; the folder's 8.4 rule is wrong for them.

## Still open

17.1.x, 17.5.x.
