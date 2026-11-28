# BIGIP-NAME-010: Which spelling does `info commands` return for qualified, relative-qualified, rooted and bare patterns?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-010
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`) and `native_qualified_inventory_report_bytes` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Which spelling does `info commands` return for qualified, relative-qualified, rooted and bare patterns?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-010-tmm](../../tcl/bigip-bq-check-010-tmm.md) · [check-010-cli](../../tcl/bigip-bq-check-010-cli.md) · [check-010-iapp](../../tcl/bigip-bq-check-010-iapp.md) · [check-010-icall](../../tcl/bigip-bq-check-010-icall.md) · [check-010-tclsh84](../../tcl/bigip-bq-check-010-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-010-tmm](../../tcl/bigip-bq-check-010-tmm.md) · [check-010-cli](../../tcl/bigip-bq-check-010-cli.md) · [check-010-iapp](../../tcl/bigip-bq-check-010-iapp.md) · [check-010-icall](../../tcl/bigip-bq-check-010-icall.md) · [check-010-tclsh84](../../tcl/bigip-bq-check-010-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-010-tmm](../../tcl/bigip-bq-check-010-tmm.md) · [check-010-cli](../../tcl/bigip-bq-check-010-cli.md) · [check-010-iapp](../../tcl/bigip-bq-check-010-iapp.md) · [check-010-icall](../../tcl/bigip-bq-check-010-icall.md) · [check-010-tclsh84](../../tcl/bigip-bq-check-010-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-010-tmm](../../tcl/bigip-bq-check-010-tmm.md) · [check-010-cli](../../tcl/bigip-bq-check-010-cli.md) · [check-010-iapp](../../tcl/bigip-bq-check-010-iapp.md) · [check-010-icall](../../tcl/bigip-bq-check-010-icall.md) · [check-010-tclsh84](../../tcl/bigip-bq-check-010-tclsh84.md) |

All evidence files for this question:

- [check-010-cli](../../tcl/bigip-bq-check-010-cli.md)
- [check-010-iapp](../../tcl/bigip-bq-check-010-iapp.md)
- [check-010-icall](../../tcl/bigip-bq-check-010-icall.md)
- [check-010-tclsh84](../../tcl/bigip-bq-check-010-tclsh84.md)
- [check-010-tmm](../../tcl/bigip-bq-check-010-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-010:

````markdown
#### BIGIP-NAME-010 — `info commands` with qualified patterns

- **Question.** Which spelling does `info commands` return for qualified, relative-qualified, rooted and bare patterns?
- **Why the toolchain needs it.** Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`) and `native_qualified_inventory_report_bytes` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: `info commands ::ns::name` returned the fully qualified name (`namespace-definition-owner`, `evidence/tcl/bigip-log-nh20261012nsowner1-tmm-RULE_INIT-0.md`). Pattern forms not otherwise measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-010
    set bnc_obs {
        def    {namespace eval ::bnq10 {}; proc ::bnq10::p {} {}; proc ::bnq10::q {} {}; proc ::bnq10g {} {}; list}
        qual   {lsort [info commands ::bnq10::*]}
        relq   {lsort [info commands bnq10::*]}
        bare   {info commands bnq10g}
        rooted {info commands ::bnq10g}
        inns   {namespace eval ::bnq10 {lsort [info commands bnq10*]}}
        innsp  {namespace eval ::bnq10 {info commands p}}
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
| `qual` | `0` `::bnq10::p ::bnq10::q` | V-ns (`commands ::test_ns_1::*`) | same |
| `relq` | `0` `::bnq10::p ::bnq10::q` | to be confirmed with tclsh8.4 | same |
| `bare` | `0` `bnq10g` | S | same |
| `rooted` | `0` `::bnq10g` | to be confirmed with tclsh8.4 | same |
| `inns` | `0` `bnq10g` | S (current namespace, then unshadowed globals) | same |
| `innsp` | `0` `p` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
