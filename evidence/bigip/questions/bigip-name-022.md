# BIGIP-NAME-022: Are `namespace ensemble`, `namespace path` and `namespace upvar` rejected as unknown subcommands?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-022
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The `8.4=!ERROR` rows of `command_resolution_vectors.txt` and the `bad option` columns of `namespace_op_vectors.txt` / `variable_resolution_vectors.txt`; `NativeNameProtocol::namespace_upvar_local_input` returns `PurposeNotModelled` for 8.4.

## What is needed

Are `namespace ensemble`, `namespace path` and `namespace upvar` rejected as unknown subcommands?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-022-tmm](../../tcl/bigip-bq-check-022-tmm.md) · [check-022-cli](../../tcl/bigip-bq-check-022-cli.md) · [check-022-iapp](../../tcl/bigip-bq-check-022-iapp.md) · [check-022-icall](../../tcl/bigip-bq-check-022-icall.md) · [check-022-tclsh84](../../tcl/bigip-bq-check-022-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-022-tmm](../../tcl/bigip-bq-check-022-tmm.md) · [check-022-cli](../../tcl/bigip-bq-check-022-cli.md) · [check-022-iapp](../../tcl/bigip-bq-check-022-iapp.md) · [check-022-icall](../../tcl/bigip-bq-check-022-icall.md) · [check-022-tclsh84](../../tcl/bigip-bq-check-022-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-022-tmm](../../tcl/bigip-bq-check-022-tmm.md) · [check-022-cli](../../tcl/bigip-bq-check-022-cli.md) · [check-022-iapp](../../tcl/bigip-bq-check-022-iapp.md) · [check-022-icall](../../tcl/bigip-bq-check-022-icall.md) · [check-022-tclsh84](../../tcl/bigip-bq-check-022-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-022-tmm](../../tcl/bigip-bq-check-022-tmm.md) · [check-022-cli](../../tcl/bigip-bq-check-022-cli.md) · [check-022-iapp](../../tcl/bigip-bq-check-022-iapp.md) · [check-022-icall](../../tcl/bigip-bq-check-022-icall.md) · [check-022-tclsh84](../../tcl/bigip-bq-check-022-tclsh84.md) |

All evidence files for this question:

- [check-022-cli](../../tcl/bigip-bq-check-022-cli.md)
- [check-022-iapp](../../tcl/bigip-bq-check-022-iapp.md)
- [check-022-icall](../../tcl/bigip-bq-check-022-icall.md)
- [check-022-tclsh84](../../tcl/bigip-bq-check-022-tclsh84.md)
- [check-022-tmm](../../tcl/bigip-bq-check-022-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-022:

````markdown
#### BIGIP-NAME-022 — Tcl 8.5+ `namespace` subcommands are absent

- **Question.** Are `namespace ensemble`, `namespace path` and `namespace upvar` rejected as unknown subcommands?
- **Why the toolchain needs it.** The `8.4=!ERROR` rows of `command_resolution_vectors.txt` and the `bad option` columns of `namespace_op_vectors.txt` / `variable_resolution_vectors.txt`; `NativeNameProtocol::namespace_upvar_local_input` returns `PurposeNotModelled` for 8.4.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, TMM (three entry points), iApp, iCall, tmsh cli: all three give the 8.4 `bad option` text (`namespace.ensemble`, `namespace.path`, `namespace.upvar` in `evidence/tcl/bigip-log-nh20261012cap2-*.md`, `…cap3-*.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-022
    set bnc_obs {
        ens   {namespace eval ::bnq22 {namespace ensemble create}}
        path  {namespace eval ::bnq22 {namespace path}}
        upvar {namespace eval ::bnq22 {namespace upvar :: bnq22a bnq22b}}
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
| `ens` | `1` `bad option "ensemble": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which` | V-ns | `0 ::bnq22` |
| `path` | `1` `bad option "path": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which` | V-ns | `0`, empty |
| `upvar` | `1` `bad option "upvar": must be children, code, current, delete, eval, exists, export, forget, import, inscope, origin, parent, qualifiers, tail, or which` | V-var | `0`, empty |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
