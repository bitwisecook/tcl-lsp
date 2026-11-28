# BIGIP-NAME-009: Does `namespace origin` follow an import to its source, return a plain command's own name, and fail with `invalid command name` for a missing one?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-009
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Import chains and origin reports are modelled from the import rows of `namespace_op_vectors.txt`; consumers use them to navigate from an imported name to its definition.

## What is needed

Does `namespace origin` follow an import to its source, return a plain command's own name, and fail with `invalid command name` for a missing one?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-009-tmm](../../tcl/bigip-bq-check-009-tmm.md) · [check-009-cli](../../tcl/bigip-bq-check-009-cli.md) · [check-009-iapp](../../tcl/bigip-bq-check-009-iapp.md) · [check-009-icall](../../tcl/bigip-bq-check-009-icall.md) · [check-009-tclsh84](../../tcl/bigip-bq-check-009-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-009-tmm](../../tcl/bigip-bq-check-009-tmm.md) · [check-009-cli](../../tcl/bigip-bq-check-009-cli.md) · [check-009-iapp](../../tcl/bigip-bq-check-009-iapp.md) · [check-009-icall](../../tcl/bigip-bq-check-009-icall.md) · [check-009-tclsh84](../../tcl/bigip-bq-check-009-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-009-tmm](../../tcl/bigip-bq-check-009-tmm.md) · [check-009-cli](../../tcl/bigip-bq-check-009-cli.md) · [check-009-iapp](../../tcl/bigip-bq-check-009-iapp.md) · [check-009-icall](../../tcl/bigip-bq-check-009-icall.md) · [check-009-tclsh84](../../tcl/bigip-bq-check-009-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-009-tmm](../../tcl/bigip-bq-check-009-tmm.md) · [check-009-cli](../../tcl/bigip-bq-check-009-cli.md) · [check-009-iapp](../../tcl/bigip-bq-check-009-iapp.md) · [check-009-icall](../../tcl/bigip-bq-check-009-icall.md) · [check-009-tclsh84](../../tcl/bigip-bq-check-009-tclsh84.md) |

All evidence files for this question:

- [check-009-cli](../../tcl/bigip-bq-check-009-cli.md)
- [check-009-iapp](../../tcl/bigip-bq-check-009-iapp.md)
- [check-009-icall](../../tcl/bigip-bq-check-009-icall.md)
- [check-009-tclsh84](../../tcl/bigip-bq-check-009-tclsh84.md)
- [check-009-tmm](../../tcl/bigip-bq-check-009-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-009:

````markdown
#### BIGIP-NAME-009 — `namespace origin`

- **Question.** Does `namespace origin` follow an import to its source, return a plain command's own name, and fail with `invalid command name` for a missing one?
- **Why the toolchain needs it.** Import chains and origin reports are modelled from the import rows of `namespace_op_vectors.txt`; consumers use them to navigate from an imported name to its definition.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: origin of an import chain is the source command (`import-chain-origin`, `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-9.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-009
    set bnc_obs {
        def   {namespace eval ::bnq9a {namespace export p}; proc ::bnq9a::p {} {return A}; namespace eval ::bnq9b {namespace import ::bnq9a::p}; list}
        imp   {namespace origin ::bnq9b::p}
        plain {namespace origin ::bnq9a::p}
        built {namespace origin set}
        miss  {namespace origin ::bnq9b::none}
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
| `imp` | `0` `::bnq9a::p` | V-ns | same |
| `plain` | `0` `::bnq9a::p` | V-ns | same |
| `built` | `0` `::set` | V-ns | same |
| `miss` | `1` `invalid command name "::bnq9b::none"` | to be confirmed with tclsh8.4 | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
