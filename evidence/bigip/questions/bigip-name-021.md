# BIGIP-NAME-021: Do the namespace's commands and variables disappear on `namespace delete`, and does a recreated namespace start empty?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-021
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::namespace_command_teardown` and the `Operation::Delete` branch of `report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Do the namespace's commands and variables disappear on `namespace delete`, and does a recreated namespace start empty?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-021-tmm](../../tcl/bigip-bq-check-021-tmm.md) · [check-021-cli](../../tcl/bigip-bq-check-021-cli.md) · [check-021-iapp](../../tcl/bigip-bq-check-021-iapp.md) · [check-021-icall](../../tcl/bigip-bq-check-021-icall.md) · [check-021-tclsh84](../../tcl/bigip-bq-check-021-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-021-tmm](../../tcl/bigip-bq-check-021-tmm.md) · [check-021-cli](../../tcl/bigip-bq-check-021-cli.md) · [check-021-iapp](../../tcl/bigip-bq-check-021-iapp.md) · [check-021-icall](../../tcl/bigip-bq-check-021-icall.md) · [check-021-tclsh84](../../tcl/bigip-bq-check-021-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-021-tmm](../../tcl/bigip-bq-check-021-tmm.md) · [check-021-cli](../../tcl/bigip-bq-check-021-cli.md) · [check-021-iapp](../../tcl/bigip-bq-check-021-iapp.md) · [check-021-icall](../../tcl/bigip-bq-check-021-icall.md) · [check-021-tclsh84](../../tcl/bigip-bq-check-021-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-021-tmm](../../tcl/bigip-bq-check-021-tmm.md) · [check-021-cli](../../tcl/bigip-bq-check-021-cli.md) · [check-021-iapp](../../tcl/bigip-bq-check-021-iapp.md) · [check-021-icall](../../tcl/bigip-bq-check-021-icall.md) · [check-021-tclsh84](../../tcl/bigip-bq-check-021-tclsh84.md) |

All evidence files for this question:

- [check-021-cli](../../tcl/bigip-bq-check-021-cli.md)
- [check-021-iapp](../../tcl/bigip-bq-check-021-iapp.md)
- [check-021-icall](../../tcl/bigip-bq-check-021-icall.md)
- [check-021-tclsh84](../../tcl/bigip-bq-check-021-tclsh84.md)
- [check-021-tmm](../../tcl/bigip-bq-check-021-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-021:

````markdown
#### BIGIP-NAME-021 — Deleting and recreating a namespace

- **Question.** Do the namespace's commands and variables disappear on `namespace delete`, and does a recreated namespace start empty?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::namespace_command_teardown` and the `Operation::Delete` branch of `report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM HTTP_REQUEST (build 0.0.26): delete then recreate gives the new proc (`evidence/tcl/bigip-r2286c-dynamic-namespace-delete.md`); recreation while active measured in TMM (`active-namespace-delete-recreate`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-021
    set bnc_obs {
        def     {namespace eval ::bnq21 {variable v OLD}; proc ::bnq21::p {} {return OLD}; list}
        del     {namespace delete ::bnq21; list [namespace exists ::bnq21] [namespace which -command ::bnq21::p] [info exists ::bnq21::v]}
        gone    {::bnq21::p}
        again   {namespace eval ::bnq21 {variable v NEW}; proc ::bnq21::p {} {return NEW}; list [::bnq21::p] [set ::bnq21::v]}
        delmiss {namespace delete ::bnq21none}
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
| `del` | `0` `0 {} 0` | V-ns | same |
| `gone` | `1` `invalid command name "::bnq21::p"` | V-ns | same |
| `again` | `0` `NEW NEW` | S | same |
| `delmiss` | `1` `unknown namespace "::bnq21none" in namespace delete command` | N | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
