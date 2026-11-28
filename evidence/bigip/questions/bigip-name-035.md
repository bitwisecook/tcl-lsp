# BIGIP-NAME-035: Does a braced reference end at the first `}`, accept any characters, and treat a trailing `(index)` as an array element?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-035
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`GRAMMAR_F5_TCL` inherits `braced_var: BracedVarStyle::FirstClose` (`rust/tcl-dialect/src/grammar.rs`); `split_array_name_braced_for_style` (`rust/tcl-syntax/src/naming.rs`) splits the element.

## What is needed

Does a braced reference end at the first `}`, accept any characters, and treat a trailing `(index)` as an array element?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-035-tmm](../../tcl/bigip-bq-check-035-tmm.md) · [check-035-cli](../../tcl/bigip-bq-check-035-cli.md) · [check-035-iapp](../../tcl/bigip-bq-check-035-iapp.md) · [check-035-icall](../../tcl/bigip-bq-check-035-icall.md) · [check-035-tclsh84](../../tcl/bigip-bq-check-035-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-035-tmm](../../tcl/bigip-bq-check-035-tmm.md) · [check-035-cli](../../tcl/bigip-bq-check-035-cli.md) · [check-035-iapp](../../tcl/bigip-bq-check-035-iapp.md) · [check-035-icall](../../tcl/bigip-bq-check-035-icall.md) · [check-035-tclsh84](../../tcl/bigip-bq-check-035-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-035-tmm](../../tcl/bigip-bq-check-035-tmm.md) · [check-035-cli](../../tcl/bigip-bq-check-035-cli.md) · [check-035-iapp](../../tcl/bigip-bq-check-035-iapp.md) · [check-035-icall](../../tcl/bigip-bq-check-035-icall.md) · [check-035-tclsh84](../../tcl/bigip-bq-check-035-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-035-tmm](../../tcl/bigip-bq-check-035-tmm.md) · [check-035-cli](../../tcl/bigip-bq-check-035-cli.md) · [check-035-iapp](../../tcl/bigip-bq-check-035-iapp.md) · [check-035-icall](../../tcl/bigip-bq-check-035-icall.md) · [check-035-tclsh84](../../tcl/bigip-bq-check-035-tclsh84.md) |

All evidence files for this question:

- [check-035-cli](../../tcl/bigip-bq-check-035-cli.md)
- [check-035-iapp](../../tcl/bigip-bq-check-035-iapp.md)
- [check-035-icall](../../tcl/bigip-bq-check-035-icall.md)
- [check-035-tclsh84](../../tcl/bigip-bq-check-035-tclsh84.md)
- [check-035-tmm](../../tcl/bigip-bq-check-035-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-035:

````markdown
#### BIGIP-NAME-035 — `${name}` and `${name(index)}`

- **Question.** Does a braced reference end at the first `}`, accept any characters, and treat a trailing `(index)` as an array element?
- **Why the toolchain needs it.** `GRAMMAR_F5_TCL` inherits `braced_var: BracedVarStyle::FirstClose` (`rust/tcl-dialect/src/grammar.rs`); `split_array_name_braced_for_style` (`rust/tcl-syntax/src/naming.rs`) splits the element.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 all four parser contexts: `${zz}b` is `XXb` (`evidence/tcl/bigip-r2286l-g-dollarbrace.md`). Build 0.0.26: braced references read the full byte-valued name in every context (`bigip-r2286m-lexical-*-braced.md`). First-close and element forms not measured.
- **Note.** `set bnq35d\x7bx FIRST` creates the variable named `bnq35d{x` without writing an unbalanced brace in the source.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-035
    set bnc_obs {
        def   {set bnq35a(k) ELEM; set {bnq35 b} SPACE; set bnq35d\x7bx FIRST; set bnq35e ESC; list}
        elem  {set r ${bnq35a(k)}}
        space {set r ${bnq35 b}}
        close {set r ${bnq35d{x}y}}
        adj   {set r ${bnq35e}tail}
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
| `elem` | `0` `ELEM` | S | same |
| `space` | `0` `SPACE` | S | same |
| `close` | `0` `FIRSTy}` | S (`BracedVarStyle::FirstClose`) | 8.6 same; 9.0: `1` `can't read "bnq35d{x}y": no such variable` |
| `adj` | `0` `ESCtail` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
