# BIGIP-NAME-025: Do `::ns::v`, `ns::v` and colon-run spellings address the namespace variable, and what are the missing-variable and missing-namespace messages?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-025
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::variable_root_input` and `report_native_variable_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`) and `is_qualified` (`rust/tcl-syntax/src/naming.rs`).

## What is needed

Do `::ns::v`, `ns::v` and colon-run spellings address the namespace variable, and what are the missing-variable and missing-namespace messages?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-025-tmm](../../tcl/bigip-bq-check-025-tmm.md) · [check-025-cli](../../tcl/bigip-bq-check-025-cli.md) · [check-025-iapp](../../tcl/bigip-bq-check-025-iapp.md) · [check-025-icall](../../tcl/bigip-bq-check-025-icall.md) · [check-025-tclsh84](../../tcl/bigip-bq-check-025-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-025-tmm](../../tcl/bigip-bq-check-025-tmm.md) · [check-025-cli](../../tcl/bigip-bq-check-025-cli.md) · [check-025-iapp](../../tcl/bigip-bq-check-025-iapp.md) · [check-025-icall](../../tcl/bigip-bq-check-025-icall.md) · [check-025-tclsh84](../../tcl/bigip-bq-check-025-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-025-tmm](../../tcl/bigip-bq-check-025-tmm.md) · [check-025-cli](../../tcl/bigip-bq-check-025-cli.md) · [check-025-iapp](../../tcl/bigip-bq-check-025-iapp.md) · [check-025-icall](../../tcl/bigip-bq-check-025-icall.md) · [check-025-tclsh84](../../tcl/bigip-bq-check-025-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-025-tmm](../../tcl/bigip-bq-check-025-tmm.md) · [check-025-cli](../../tcl/bigip-bq-check-025-cli.md) · [check-025-iapp](../../tcl/bigip-bq-check-025-iapp.md) · [check-025-icall](../../tcl/bigip-bq-check-025-icall.md) · [check-025-tclsh84](../../tcl/bigip-bq-check-025-tclsh84.md) |

All evidence files for this question:

- [check-025-cli](../../tcl/bigip-bq-check-025-cli.md)
- [check-025-iapp](../../tcl/bigip-bq-check-025-iapp.md)
- [check-025-icall](../../tcl/bigip-bq-check-025-icall.md)
- [check-025-tclsh84](../../tcl/bigip-bq-check-025-tclsh84.md)
- [check-025-tmm](../../tcl/bigip-bq-check-025-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-025:

````markdown
#### BIGIP-NAME-025 — Qualified variable names: read, write, missing parent

- **Question.** Do `::ns::v`, `ns::v` and colon-run spellings address the namespace variable, and what are the missing-variable and missing-namespace messages?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::variable_root_input` and `report_native_variable_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`) and `is_qualified` (`rust/tcl-syntax/src/naming.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST: `::ns:::x` equals `::ns::x` (`evidence/tcl/bigip-r2286c-dynamic-colon-names.md`). 21.1.0.1, all seven contexts: `can't set "absent::x": parent namespace doesn't exist`, `can't read "::ns::absent": no such variable` (`relative-variable-missing-parent`, `error-missing-variable`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-025
    set bnc_obs {
        def    {namespace eval ::bnq25 {variable v NSVAL}; set ::bnq25g GVAL; list}
        abs    {set ::bnq25::v}
        rel    {set bnq25::v}
        dollar {list $::bnq25::v $bnq25::v ${::bnq25::v} $::bnq25g}
        wr     {set ::bnq25::w 5; set bnq25::w}
        nopar  {set ::bnq25none::x 1}
        rdmiss {set ::bnq25::none}
        triple {set ::bnq25:::v}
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
| `abs` | `0` `NSVAL` | V-var | same |
| `rel` | `0` `NSVAL` | V-var | same |
| `dollar` | `0` `NSVAL NSVAL NSVAL GVAL` | S | same |
| `wr` | `0` `5` | S | same |
| `nopar` | `1` `can't set "::bnq25none::x": parent namespace doesn't exist` | V-var | same |
| `rdmiss` | `1` `can't read "::bnq25::none": no such variable` | V-var | same |
| `triple` | `0` `NSVAL` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
