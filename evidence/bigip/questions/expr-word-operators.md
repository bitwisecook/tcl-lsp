# Do the word comparison operators work on literals, and outside iRules?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 15 and item 22 (TS-04)
- **Waiting on it:** the optimiser; `tmm_word_boolean_operators_are_rewritten_to_their_tcl_equivalents`; `tcl-cli` `opt_detects_the_irules_dialect_without_the_flag`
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
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `1 1 1 1`; `and`/`or`/`not` work (`1 0 1 1 1`, TS-04). | [expr-word-operators-literals](../../tcl/bigip-bq-expr-word-operators-literals.md) · [expr-word-booleans](../../tcl/bigip-bq-expr-word-booleans.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall | The same operators work: `1 1 1 1`, `1 1 1`. | [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md) · [format-clock-expr-icall](../../tcl/bigip-bq-format-clock-expr-icall.md) |
| 2026-11-28 | tclsh 8.4.13 / 8.5.13 | on-box tclsh | Syntax error / invalid bareword. | [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md) |

All evidence files for this question:

- [expr-word-booleans](../../tcl/bigip-bq-expr-word-booleans.md)
- [expr-word-operators-literals](../../tcl/bigip-bq-expr-word-operators-literals.md)
- [format-clock-expr-cli](../../tcl/bigip-bq-format-clock-expr-cli.md)
- [format-clock-expr-icall](../../tcl/bigip-bq-format-clock-expr-icall.md)
- [format-clock-expr-tclsh84](../../tcl/bigip-bq-format-clock-expr-tclsh84.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 15:

```markdown
15. **Word operators on literals.** `if {"abcde" contains "cd"} {…}` in an
    iRule is folded to its body. Run
    `log local0. "[expr {"abcde" contains "cd"}] [expr {"abcde" starts_with "ab"}] [expr {"abcde" ends_with "de"}] [expr {"abc" equals "abc"}]"`
    on TMM; expected `1 1 1 1`. Also say whether tmsh and iApp Tcl accept
    these operators at all: the optimiser assumes only iRules has them.
```

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 22:

```markdown
22. **TS-04, word boolean operators.** Tests: `tmm_word_boolean_operators_are_rewritten_to_their_tcl_equivalents`; `tcl-cli` `opt_detects_the_irules_dialect_without_the_flag`, `dis_lowers_word_operators_for_the_detected_dialect`. In an event log `[expr {1 and 1}]`, `[expr {1 and 0}]`, `[expr {not 0}]`, `[expr {1 or 0}]`, `[expr {"a" eq "a"}]`. Confirms: 1, 0, 1, 1, 1 (tclsh 8.4 to 9.1 reject the first four as a syntax error or invalid bareword, which is why the rule loader's rewrite exists), so a condition built from them may be folded by the optimiser.
```


## What the answers mean

The optimiser's assumption that only iRules have them is wrong: tmsh, iApp and iCall Tcl have them too.

## Still open

17.1.x, 17.5.x.
