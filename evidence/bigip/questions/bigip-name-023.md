# BIGIP-NAME-023: Does `namespace code` capture the defining namespace, and how does `namespace inscope` pass extra arguments and report a missing namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-023
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Callback prefixes are resolved by the analyser from the captured namespace; the missing-namespace wording is the `Operation::Inscope` branch of `report_native_namespace_operation_error`.

## What is needed

Does `namespace code` capture the defining namespace, and how does `namespace inscope` pass extra arguments and report a missing namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-023-tmm](../../tcl/bigip-bq-check-023-tmm.md) · [check-023-cli](../../tcl/bigip-bq-check-023-cli.md) · [check-023-iapp](../../tcl/bigip-bq-check-023-iapp.md) · [check-023-icall](../../tcl/bigip-bq-check-023-icall.md) · [check-023-tclsh84](../../tcl/bigip-bq-check-023-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-023-tmm](../../tcl/bigip-bq-check-023-tmm.md) · [check-023-cli](../../tcl/bigip-bq-check-023-cli.md) · [check-023-iapp](../../tcl/bigip-bq-check-023-iapp.md) · [check-023-icall](../../tcl/bigip-bq-check-023-icall.md) · [check-023-tclsh84](../../tcl/bigip-bq-check-023-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-023-tmm](../../tcl/bigip-bq-check-023-tmm.md) · [check-023-cli](../../tcl/bigip-bq-check-023-cli.md) · [check-023-iapp](../../tcl/bigip-bq-check-023-iapp.md) · [check-023-icall](../../tcl/bigip-bq-check-023-icall.md) · [check-023-tclsh84](../../tcl/bigip-bq-check-023-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-023-tmm](../../tcl/bigip-bq-check-023-tmm.md) · [check-023-cli](../../tcl/bigip-bq-check-023-cli.md) · [check-023-iapp](../../tcl/bigip-bq-check-023-iapp.md) · [check-023-icall](../../tcl/bigip-bq-check-023-icall.md) · [check-023-tclsh84](../../tcl/bigip-bq-check-023-tclsh84.md) |

All evidence files for this question:

- [check-023-cli](../../tcl/bigip-bq-check-023-cli.md)
- [check-023-iapp](../../tcl/bigip-bq-check-023-iapp.md)
- [check-023-icall](../../tcl/bigip-bq-check-023-icall.md)
- [check-023-tclsh84](../../tcl/bigip-bq-check-023-tclsh84.md)
- [check-023-tmm](../../tcl/bigip-bq-check-023-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-023:

````markdown
#### BIGIP-NAME-023 — `namespace code` and `namespace inscope`

- **Question.** Does `namespace code` capture the defining namespace, and how does `namespace inscope` pass extra arguments and report a missing namespace?
- **Why the toolchain needs it.** Callback prefixes are resolved by the analyser from the captured namespace; the missing-namespace wording is the `Operation::Inscope` branch of `report_native_namespace_operation_error`.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, six contexts: `namespace code` returns `::namespace inscope <ns> {script}` (`namespace.code`); deleted target gives the 8.4 wording in all seven (`namespace-code-deleted`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-023
    set bnc_obs {
        def  {namespace eval ::bnq23 {}; proc ::bnq23::bnq23p {a} {return [list NS $a]}; proc ::bnq23p {a} {return [list GLOBAL $a]}; list}
        code {namespace eval ::bnq23 {namespace code {bnq23p X}}}
        run  {eval [namespace eval ::bnq23 {namespace code {bnq23p X}}]}
        insc {namespace inscope ::bnq23 bnq23p {Y Z}}
        miss {namespace inscope ::bnq23none {set x}}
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
| `code` | `0` `::namespace inscope ::bnq23 {bnq23p X}` | S | same |
| `run` | `0` `NS X` | S | same |
| `insc` | `0` `NS {Y Z}` | S | same |
| `miss` | `1` `unknown namespace "::bnq23none" in inscope namespace command` | N | `namespace "::bnq23none" not found` |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
