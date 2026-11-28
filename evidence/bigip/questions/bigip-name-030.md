# BIGIP-NAME-030: Do `uplevel 1`, the default level and `#0` evaluate in the expected frame and namespace, and what does `info level` report?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-030
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Frame targets for forwarded names come from the frame kinds in `variable_resolution_vectors.txt`; the harness in this document also depends on `uplevel #0` reaching the global frame.

## What is needed

Do `uplevel 1`, the default level and `#0` evaluate in the expected frame and namespace, and what does `info level` report?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-030-tmm](../../tcl/bigip-bq-check-030-tmm.md) · [check-030-cli](../../tcl/bigip-bq-check-030-cli.md) · [check-030-iapp](../../tcl/bigip-bq-check-030-iapp.md) · [check-030-icall](../../tcl/bigip-bq-check-030-icall.md) · [check-030-tclsh84](../../tcl/bigip-bq-check-030-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-030-tmm](../../tcl/bigip-bq-check-030-tmm.md) · [check-030-cli](../../tcl/bigip-bq-check-030-cli.md) · [check-030-iapp](../../tcl/bigip-bq-check-030-iapp.md) · [check-030-icall](../../tcl/bigip-bq-check-030-icall.md) · [check-030-tclsh84](../../tcl/bigip-bq-check-030-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-030-tmm](../../tcl/bigip-bq-check-030-tmm.md) · [check-030-cli](../../tcl/bigip-bq-check-030-cli.md) · [check-030-iapp](../../tcl/bigip-bq-check-030-iapp.md) · [check-030-icall](../../tcl/bigip-bq-check-030-icall.md) · [check-030-tclsh84](../../tcl/bigip-bq-check-030-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-030-tmm](../../tcl/bigip-bq-check-030-tmm.md) · [check-030-cli](../../tcl/bigip-bq-check-030-cli.md) · [check-030-iapp](../../tcl/bigip-bq-check-030-iapp.md) · [check-030-icall](../../tcl/bigip-bq-check-030-icall.md) · [check-030-tclsh84](../../tcl/bigip-bq-check-030-tclsh84.md) |

All evidence files for this question:

- [check-030-cli](../../tcl/bigip-bq-check-030-cli.md)
- [check-030-iapp](../../tcl/bigip-bq-check-030-iapp.md)
- [check-030-icall](../../tcl/bigip-bq-check-030-icall.md)
- [check-030-tclsh84](../../tcl/bigip-bq-check-030-tclsh84.md)
- [check-030-tmm](../../tcl/bigip-bq-check-030-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-030:

````markdown
#### BIGIP-NAME-030 — `uplevel` level forms

- **Question.** Do `uplevel 1`, the default level and `#0` evaluate in the expected frame and namespace, and what does `info level` report?
- **Why the toolchain needs it.** Frame targets for forwarded names come from the frame kinds in `variable_resolution_vectors.txt`; the harness in this document also depends on `uplevel #0` reaching the global frame.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST: `uplevel 1` and `uplevel #0` as 8.4 (`evidence/tcl/bigip-r2286c-dynamic-uplevel.md`, `…-uplevel-absolute.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-030
    set bnc_obs {
        one   {proc ::bnq30u {} {uplevel 1 {set x UP}}; proc ::bnq30c {} {set x 0; ::bnq30u; return $x}; ::bnq30c}
        deflt {proc ::bnq30u2 {} {uplevel {set x DEF}}; proc ::bnq30c2 {} {set x 0; ::bnq30u2; return $x}; ::bnq30c2}
        abs   {proc ::bnq30u3 {} {uplevel #0 {set bnq30g ABS}}; ::bnq30u3; set ::bnq30g}
        ns    {proc ::bnq30u4 {} {uplevel 1 {namespace current}}; namespace eval ::bnq30 {::bnq30u4}}
        level {proc ::bnq30l {} {info level}; proc ::bnq30l2 {} {::bnq30l}; list [info level] [::bnq30l] [::bnq30l2]}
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
| `one` | `0` `UP` | S | same |
| `deflt` | `0` `DEF` | S | same |
| `abs` | `0` `ABS` | S | same |
| `ns` | `0` `::bnq30` | S | same |
| `level` | `0` `0 1 2` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
