# Do `~`, unary `-` and unary `+` bind tighter than an iRules word comparison, as `!` and `not` do?

- **Status:** answered on 21.1
- **Asked by:** issue #2165 (group 15 audit, branch `claude/group15-2165`); follows [expr-prefix-operator-grouping](expr-prefix-operator-grouping.md), which measured `!` and `not` only
- **Waiting on it:** `_tight_prefix_symbols` in `rust/tcl-irule-test/tcl/expr_ops.tcl`; `prefix_negation_binds_tighter_than_a_custom_comparison` in `rust/tcl-irule-test/src/live.rs`; `UNARY_BP` in `rust/tcl-syntax/src/expr/parser.rs`
- **Releases wanted:** 21.x only (owner decision, 28 November 2026)

## Why it is asked

On 21.1 TMM, `!` and `not` bind tighter than a word comparison: `! "abc" contains "z"` is `(! "abc") contains "z"` and
raises `can't use non-numeric string as operand of "!"`. The iRule test harness now groups `!` and `not` that way. It
still groups `~`, unary `-` and unary `+` the loose way, `~ (A contains B)`, because nothing measures them. The compiler
groups all four prefix operators tight (`UNARY_BP`, one value for every prefix operator). If TMM groups `~`, `-` and `+`
tight too, they join `_tight_prefix_symbols` and the harness and compiler agree. If any of them groups loose, the
compiler is wrong for that operator.

## What is needed

TMM `RULE_INIT` on 21.x. For each row, which of the two columns TMM reports, or the exact error text:

| Row | Expression | Tight `(op A) cmp B` | Loose `op (A cmp B)` |
|---|---|---|---|
| T1 | `~ 1 contains "2"` | 1 (`-2` contains `2`) | -1 (`~0`) |
| T2 | `- 1 starts_with "-"` | 1 (`-1` starts with `-`) | 0 (`-0`) |
| T3 | `+ "abc" contains "a"` | error, non-numeric operand of `+` | 1 |
| T4 | `- "abc" contains "a"` | error, non-numeric operand of `-` | -1 |

Controls, which name the grouping with parentheses: `(~ 1) contains "2"` gives 1 and `~ (1 contains "2")` gives -1;
`(- 1) starts_with "-"` gives 1 and `- (1 starts_with "-")` gives 0; `+ ("abc" contains "a")` gives 1.

Do not infer these from the `!` and `not` rows, and do not take them from stock `tclsh`, which has no word comparisons.

## Procedure

```tcl
ltm rule /Common/bnc_ra {
when RULE_INIT {
log local0. "PFX1|[catch {expr {~ 1 contains "2"}} r1] $r1 | [catch {expr {(~ 1) contains "2"}} r2] $r2 | [catch {expr {~ (1 contains "2")}} r3] $r3"
log local0. "PFX2|[catch {expr {- 1 starts_with "-"}} r1] $r1 | [catch {expr {(- 1) starts_with "-"}} r2] $r2 | [catch {expr {- (1 starts_with "-")}} r3] $r3"
log local0. "PFX3|[catch {expr {+ "abc" contains "a"}} r1] $r1 | [catch {expr {- "abc" contains "a"}} r2] $r2 | [catch {expr {+ ("abc" contains "a")}} r3] $r3"
}
}
```

Merge it with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md) as for
[expr-prefix-before-word-comparison](../../tcl/bigip-bq-expr-prefix-before-word-comparison.md); `RULE_INIT` runs on
every TMM at load, so no virtual server is needed. Record the `/var/log/ltm` lines verbatim, errors included.

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-12-24 | 21.1.0.4 build 0.0.3 | TMM `RULE_INIT` | `~`, unary `-` and unary `+` bind tighter than `contains` and `starts_with` | [Lab answers of 24 December](../lab3-2026-12-24/README.md) |

## What the answers mean

They group as `!` and `not` do, and as the compiler reads them. The iRule test harness groups them loosely (issue #3499).

## Still open

Other releases.
