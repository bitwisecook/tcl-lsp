# BIGIP-NAME-034: In a `$name(index)` substitution, is the index everything up to the first `)`, with variable and command substitution inside it and spaces allowed?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-034
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`GRAMMAR_F5_TCL` (`rust/tcl-dialect/src/model/family.rs`) inherits `array_index: ArrayIndexSyntax::Tcl8` and `var_syntax: VarSyntax::Tcl` from the 8.4 grammar (`rust/tcl-dialect/src/grammar.rs`); the scanner is `scan_var_ref` (`rust/tcl-lexer/src/word_parts.rs`).

## What is needed

In a `$name(index)` substitution, is the index everything up to the first `)`, with variable and command substitution inside it and spaces allowed?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-034-tmm](../../tcl/bigip-bq-check-034-tmm.md) · [check-034-cli](../../tcl/bigip-bq-check-034-cli.md) · [check-034-iapp](../../tcl/bigip-bq-check-034-iapp.md) · [check-034-icall](../../tcl/bigip-bq-check-034-icall.md) · [check-034-tclsh84](../../tcl/bigip-bq-check-034-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-034-tmm](../../tcl/bigip-bq-check-034-tmm.md) · [check-034-cli](../../tcl/bigip-bq-check-034-cli.md) · [check-034-iapp](../../tcl/bigip-bq-check-034-iapp.md) · [check-034-icall](../../tcl/bigip-bq-check-034-icall.md) · [check-034-tclsh84](../../tcl/bigip-bq-check-034-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-034-tmm](../../tcl/bigip-bq-check-034-tmm.md) · [check-034-cli](../../tcl/bigip-bq-check-034-cli.md) · [check-034-iapp](../../tcl/bigip-bq-check-034-iapp.md) · [check-034-icall](../../tcl/bigip-bq-check-034-icall.md) · [check-034-tclsh84](../../tcl/bigip-bq-check-034-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-034-tmm](../../tcl/bigip-bq-check-034-tmm.md) · [check-034-cli](../../tcl/bigip-bq-check-034-cli.md) · [check-034-iapp](../../tcl/bigip-bq-check-034-iapp.md) · [check-034-icall](../../tcl/bigip-bq-check-034-icall.md) · [check-034-tclsh84](../../tcl/bigip-bq-check-034-tclsh84.md) |

All evidence files for this question:

- [check-034-cli](../../tcl/bigip-bq-check-034-cli.md)
- [check-034-iapp](../../tcl/bigip-bq-check-034-iapp.md)
- [check-034-icall](../../tcl/bigip-bq-check-034-icall.md)
- [check-034-tclsh84](../../tcl/bigip-bq-check-034-tclsh84.md)
- [check-034-tmm](../../tcl/bigip-bq-check-034-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-034:

````markdown
#### BIGIP-NAME-034 — `$name(index)`: where the index ends and what it may contain

- **Question.** In a `$name(index)` substitution, is the index everything up to the first `)`, with variable and command substitution inside it and spaces allowed?
- **Why the toolchain needs it.** `GRAMMAR_F5_TCL` (`rust/tcl-dialect/src/model/family.rs`) inherits `array_index: ArrayIndexSyntax::Tcl8` and `var_syntax: VarSyntax::Tcl` from the 8.4 grammar (`rust/tcl-dialect/src/grammar.rs`); the scanner is `scan_var_ref` (`rust/tcl-lexer/src/word_parts.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26, TMM and tmsh-hosted contexts: an unterminated index is `missing )` (lexical byte scan, `docs/design/analysis/name-resolution-proofs/bigip-lexical-byte-singleton-domain.md`). Index content rules not measured through `$`.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-034
    set bnc_obs {
        def   {array set bnq34 {k K {x(y} XY {a b} AB p::q PQ {} EMPTY}; set bnq34i k; list}
        plain {set r $bnq34(k)}
        var   {set r $bnq34($bnq34i)}
        cmd   {set r $bnq34([string tolower K])}
        space {set r $bnq34(a b)}
        nest  {set r $bnq34(x(y))}
        empty {set r $bnq34()}
        colon {set r $bnq34(p::q)}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `def` | `0`, empty | S | same |
| `plain` | `0` `K` | S | same |
| `var` | `0` `K` | S | same |
| `cmd` | `0` `K` | S | same |
| `space` | `0` `AB` | S | same |
| `nest` | `0` `XY)` | S (first `)` closes; `ArrayIndexSyntax::Tcl8`) | 8.6 same; 9.0 rejects `(` in an index (`ArrayIndexSyntax::Tcl9`) |
| `empty` | `0` `EMPTY` | S | same |
| `colon` | `0` `PQ` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
