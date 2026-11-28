# BIGIP-NAME-018: What do the three queries return, and which wording does a missing namespace produce?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-018
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`) has an 8.4-only `legacy` branch: `unknown namespace "…" in namespace <sub> command`. 8.5 and later say `namespace "…" not found`. F5 is assumed to use the 8.4 wording.

## What is needed

What do the three queries return, and which wording does a missing namespace produce?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-018-tmm](../../tcl/bigip-bq-check-018-tmm.md) · [check-018-cli](../../tcl/bigip-bq-check-018-cli.md) · [check-018-iapp](../../tcl/bigip-bq-check-018-iapp.md) · [check-018-icall](../../tcl/bigip-bq-check-018-icall.md) · [check-018-tclsh84](../../tcl/bigip-bq-check-018-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-018-tmm](../../tcl/bigip-bq-check-018-tmm.md) · [check-018-cli](../../tcl/bigip-bq-check-018-cli.md) · [check-018-iapp](../../tcl/bigip-bq-check-018-iapp.md) · [check-018-icall](../../tcl/bigip-bq-check-018-icall.md) · [check-018-tclsh84](../../tcl/bigip-bq-check-018-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-018-tmm](../../tcl/bigip-bq-check-018-tmm.md) · [check-018-cli](../../tcl/bigip-bq-check-018-cli.md) · [check-018-iapp](../../tcl/bigip-bq-check-018-iapp.md) · [check-018-icall](../../tcl/bigip-bq-check-018-icall.md) · [check-018-tclsh84](../../tcl/bigip-bq-check-018-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-018-tmm](../../tcl/bigip-bq-check-018-tmm.md) · [check-018-cli](../../tcl/bigip-bq-check-018-cli.md) · [check-018-iapp](../../tcl/bigip-bq-check-018-iapp.md) · [check-018-icall](../../tcl/bigip-bq-check-018-icall.md) · [check-018-tclsh84](../../tcl/bigip-bq-check-018-tclsh84.md) |

All evidence files for this question:

- [check-018-cli](../../tcl/bigip-bq-check-018-cli.md)
- [check-018-iapp](../../tcl/bigip-bq-check-018-iapp.md)
- [check-018-icall](../../tcl/bigip-bq-check-018-icall.md)
- [check-018-tclsh84](../../tcl/bigip-bq-check-018-tclsh84.md)
- [check-018-tmm](../../tcl/bigip-bq-check-018-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-018:

````markdown
#### BIGIP-NAME-018 — `namespace current`, `parent`, `children` and their missing-namespace messages

- **Question.** What do the three queries return, and which wording does a missing namespace produce?
- **Why the toolchain needs it.** `report_native_namespace_operation_error` (`rust/tcl-syntax/src/naming/native.rs`) has an 8.4-only `legacy` branch: `unknown namespace "…" in namespace <sub> command`. 8.5 and later say `namespace "…" not found`. F5 is assumed to use the 8.4 wording.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: `unknown namespace "…" in inscope namespace command` (8.4 wording) for `namespace inscope` (`error-missing-namespace`). `parent` and `children` wording not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-018
    set bnc_obs {
        def     {namespace eval ::bnq18::kid {}; list}
        cur     {namespace eval ::bnq18::kid {list [namespace current] [namespace parent]}}
        parg    {list [namespace parent ::bnq18::kid] [namespace parent ::bnq18] [namespace parent ::]}
        kids    {list [namespace children ::bnq18] [namespace children :: ::bnq18*] [namespace children ::bnq18::kid]}
        parmiss {namespace parent ::bnq18::none}
        kidmiss {namespace children ::bnq18::none}
        relmiss {namespace eval ::bnq18 {namespace children none}}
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
| `cur` | `0` `::bnq18::kid ::bnq18` | S | same |
| `parg` | `0` `::bnq18 :: {}` | S | same |
| `kids` | `0` `::bnq18::kid ::bnq18 {}` | V-ns | same |
| `parmiss` | `1` `unknown namespace "::bnq18::none" in namespace parent command` | N (`legacy` branch) | `namespace "::bnq18::none" not found` |
| `kidmiss` | `1` `unknown namespace "::bnq18::none" in namespace children command` | V-ns | `namespace "::bnq18::none" not found` |
| `relmiss` | `1` `unknown namespace "none" in namespace children command` | V-ns | `namespace "none" not found in "::bnq18"` |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
