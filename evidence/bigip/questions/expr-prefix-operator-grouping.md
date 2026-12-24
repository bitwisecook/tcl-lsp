# Does a prefix operator bind tighter than an iRules word comparison?

- **Status:** partly answered
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` section 6 item 12
- **Waiting on it:** `UNARY_BP` in `rust/tcl-syntax/src/expr/parser.rs`; `rust/tcl-irule-test/tcl/expr_ops.tcl`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

See the source item named in **Asked by**; its text is the full question.

## What is needed

The observations the source item lists, in TMM unless it names another context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | `! "abc" contains "z"` → error `can't use non-numeric string as operand of "!"`; `not 1 starts_with ""` → 1; `! ("abc" contains "z")` → 1. | [expr-prefix-before-word-comparison](../../tcl/bigip-bq-expr-prefix-before-word-comparison.md) |
| 2026-12-24 (reported) | 21.1.0.4 build 0.0.3 | TMM `RULE_INIT` | `~ 1 contains "2"` → 1; `- 1 starts_with "-"` → 1; `+ "abc" contains "a"` and `- "abc" contains "a"` → error `can't use non-numeric string as operand of` the operator. | Results only, in [#3499](https://github.com/bitwisecook/tcl-lsp/issues/3499); the script is not in the repository |

All evidence files for this question:

- [expr-prefix-before-word-comparison](../../tcl/bigip-bq-expr-prefix-before-word-comparison.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` section 6 item 12:

```markdown
12. **Prefix operator before an iRules comparison** (issue #2165). Not a
    naming question. The compiler groups `! A contains B` as
    `(! A) contains B` (`UNARY_BP` in `rust/tcl-syntax/src/expr/parser.rs`
    against the F5 comparison rows in `rust/tcl-dialect/src/model/expr_grammar.rs`);
    `rust/tcl-irule-test/tcl/expr_ops.tcl` groups it as `! (A contains B)`.
    Run in TMM `RULE_INIT`:
    `log local0. "[catch {expr {! "abc" contains "z"}} r1] $r1 | [catch {expr {not 1 starts_with ""}} r2] $r2"`.
    If TMM groups the comparison tighter than the prefix operator, `UNARY_BP`
    is wrong for F5's custom comparisons and the compiler needs the fix; the
    harness's refusal of `not` (`_refuse_unmeasured_prefix_grouping`) can
    then be replaced by that grouping.
```


## What the answers mean

All five prefix operators bind tighter: `(! A) contains B`. The compiler's `UNARY_BP` is right, and `tcl-irule-test`'s `expr_ops.tcl` groups them the same way.

## Still open

An evidence file for `~`, `-` and `+` with the exact script. `!` and `not` have one.
