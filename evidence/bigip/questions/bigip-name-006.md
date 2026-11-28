# BIGIP-NAME-006: Does `ns::` (any number of trailing colons) name the command whose simple name is the empty string in `ns`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-006
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `ends_with_separator` and `written_command_tail` (`rust/tcl-syntax/src/naming.rs`) and the empty-tail slot in `NativeNameProtocol::command_lookup_slot` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Does `ns::` (any number of trailing colons) name the command whose simple name is the empty string in `ns`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-006-tmm](../../tcl/bigip-bq-check-006-tmm.md) · [check-006-cli](../../tcl/bigip-bq-check-006-cli.md) · [check-006-iapp](../../tcl/bigip-bq-check-006-iapp.md) · [check-006-icall](../../tcl/bigip-bq-check-006-icall.md) · [check-006-tclsh84](../../tcl/bigip-bq-check-006-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-006-tmm](../../tcl/bigip-bq-check-006-tmm.md) · [check-006-cli](../../tcl/bigip-bq-check-006-cli.md) · [check-006-iapp](../../tcl/bigip-bq-check-006-iapp.md) · [check-006-icall](../../tcl/bigip-bq-check-006-icall.md) · [check-006-tclsh84](../../tcl/bigip-bq-check-006-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-006-tmm](../../tcl/bigip-bq-check-006-tmm.md) · [check-006-cli](../../tcl/bigip-bq-check-006-cli.md) · [check-006-iapp](../../tcl/bigip-bq-check-006-iapp.md) · [check-006-icall](../../tcl/bigip-bq-check-006-icall.md) · [check-006-tclsh84](../../tcl/bigip-bq-check-006-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-006-tmm](../../tcl/bigip-bq-check-006-tmm.md) · [check-006-cli](../../tcl/bigip-bq-check-006-cli.md) · [check-006-iapp](../../tcl/bigip-bq-check-006-iapp.md) · [check-006-icall](../../tcl/bigip-bq-check-006-icall.md) · [check-006-tclsh84](../../tcl/bigip-bq-check-006-tclsh84.md) |

All evidence files for this question:

- [check-006-cli](../../tcl/bigip-bq-check-006-cli.md)
- [check-006-iapp](../../tcl/bigip-bq-check-006-iapp.md)
- [check-006-icall](../../tcl/bigip-bq-check-006-icall.md)
- [check-006-tclsh84](../../tcl/bigip-bq-check-006-tclsh84.md)
- [check-006-tmm](../../tcl/bigip-bq-check-006-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-006:

````markdown
#### BIGIP-NAME-006 — Trailing `::` names the empty-named command

- **Question.** Does `ns::` (any number of trailing colons) name the command whose simple name is the empty string in `ns`?
- **Why the toolchain needs it.** Selects `ends_with_separator` and `written_command_tail` (`rust/tcl-syntax/src/naming.rs`) and the empty-tail slot in `NativeNameProtocol::command_lookup_slot` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: `::ns:::` reached the `{}` proc (`colon-run-and-empty-tail`); empty computed head reached `{}` in all seven contexts (`empty-command-head`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-006
    set bnc_obs {
        def   {namespace eval ::bnq6 {}; proc ::bnq6:: {} {return EMPTYTAIL}; list}
        two   {::bnq6::}
        three {::bnq6:::}
        rel   {bnq6::}
        which {namespace which -command ::bnq6::}
        info  {info commands ::bnq6::*}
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
| `def` | `0`, empty | V-ns | same |
| `two` | `0` `EMPTYTAIL` | V-cmd (`::x::`) | same |
| `three` | `0` `EMPTYTAIL` | V-cmd (`::x:::`) | same |
| `rel` | `0` `EMPTYTAIL` | V-cmd (`x::`) | same |
| `which` | `0` `::bnq6::` | to be confirmed with tclsh8.4 | same |
| `info` | `0` `::bnq6::` | to be confirmed with tclsh8.4 | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
