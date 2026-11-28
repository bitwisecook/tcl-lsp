# BIGIP-NAME-027: How does `variable` treat alternating name/value arguments, a trailing name without a value, qualified names and array-element names?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-027
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Declarations feed `NativeCompiledVariableRecipe` (`rust/tcl-syntax/src/naming/compiled_variables.rs`), which has 8.4-specific handling of declared names.

## What is needed

How does `variable` treat alternating name/value arguments, a trailing name without a value, qualified names and array-element names?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-027-tmm](../../tcl/bigip-bq-check-027-tmm.md) · [check-027-cli](../../tcl/bigip-bq-check-027-cli.md) · [check-027-iapp](../../tcl/bigip-bq-check-027-iapp.md) · [check-027-icall](../../tcl/bigip-bq-check-027-icall.md) · [check-027-tclsh84](../../tcl/bigip-bq-check-027-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-027-tmm](../../tcl/bigip-bq-check-027-tmm.md) · [check-027-cli](../../tcl/bigip-bq-check-027-cli.md) · [check-027-iapp](../../tcl/bigip-bq-check-027-iapp.md) · [check-027-icall](../../tcl/bigip-bq-check-027-icall.md) · [check-027-tclsh84](../../tcl/bigip-bq-check-027-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-027-tmm](../../tcl/bigip-bq-check-027-tmm.md) · [check-027-cli](../../tcl/bigip-bq-check-027-cli.md) · [check-027-iapp](../../tcl/bigip-bq-check-027-iapp.md) · [check-027-icall](../../tcl/bigip-bq-check-027-icall.md) · [check-027-tclsh84](../../tcl/bigip-bq-check-027-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-027-tmm](../../tcl/bigip-bq-check-027-tmm.md) · [check-027-cli](../../tcl/bigip-bq-check-027-cli.md) · [check-027-iapp](../../tcl/bigip-bq-check-027-iapp.md) · [check-027-icall](../../tcl/bigip-bq-check-027-icall.md) · [check-027-tclsh84](../../tcl/bigip-bq-check-027-tclsh84.md) |

All evidence files for this question:

- [check-027-cli](../../tcl/bigip-bq-check-027-cli.md)
- [check-027-iapp](../../tcl/bigip-bq-check-027-iapp.md)
- [check-027-icall](../../tcl/bigip-bq-check-027-icall.md)
- [check-027-tclsh84](../../tcl/bigip-bq-check-027-tclsh84.md)
- [check-027-tmm](../../tcl/bigip-bq-check-027-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-027:

````markdown
#### BIGIP-NAME-027 — The `variable` command

- **Question.** How does `variable` treat alternating name/value arguments, a trailing name without a value, qualified names and array-element names?
- **Why the toolchain needs it.** Declarations feed `NativeCompiledVariableRecipe` (`rust/tcl-syntax/src/naming/compiled_variables.rs`), which has 8.4-specific handling of declared names.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: `variable a b` assigns `b` to `a` and declares nothing called `b` (`variable-alternating-arguments`). TMM: a proc's `variable x` links the namespace variable (`variable-declaration-link`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-027
    set bnc_obs {
        decl   {namespace eval ::bnq27 {variable a 1 b 2 c}; list [set ::bnq27::a] [set ::bnq27::b] [info exists ::bnq27::c] [namespace which -variable ::bnq27::c]}
        inproc {proc ::bnq27::p {} {variable a; incr a; return $a}; ::bnq27::p}
        qual   {proc ::bnq27q {} {variable ::bnq27::b; return $b}; ::bnq27q}
        undef  {proc ::bnq27::r {} {variable c; info exists c}; ::bnq27::r}
        alt    {namespace eval ::bnq27 {variable x y; list $x [info exists y]}}
        arr    {namespace eval ::bnq27 {variable e(k) 1}}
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
| `decl` | `0` `1 2 0 ::bnq27::c` | S | same |
| `inproc` | `0` `2` | V-var | same |
| `qual` | `0` `2` | V-var | same |
| `undef` | `0` `0` | S | same |
| `alt` | `0` `y 0` | S | same |
| `arr` | `1` `can't define "e(k)": name refers to an element in an array` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
