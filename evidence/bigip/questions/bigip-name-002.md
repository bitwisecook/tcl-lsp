# BIGIP-NAME-002: Does a bare command name resolve in the current namespace first and an absolute name only in the named namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-002
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects the candidate order in `resolve_command_with` and `command_resolution_candidates` (`rust/tcl-syntax/src/naming.rs`). `NativeNameProtocol::for_point` (`rust/tcl-syntax/src/naming/native.rs`) returns `None` for `Family::F5Tcl` and `Family::F5Irules`, so the 8.4 order is an assumption for F5.

## What is needed

Does a bare command name resolve in the current namespace first and an absolute name only in the named namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-002-tmm](../../tcl/bigip-bq-check-002-tmm.md) · [check-002-cli](../../tcl/bigip-bq-check-002-cli.md) · [check-002-iapp](../../tcl/bigip-bq-check-002-iapp.md) · [check-002-icall](../../tcl/bigip-bq-check-002-icall.md) · [check-002-tclsh84](../../tcl/bigip-bq-check-002-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-002-tmm](../../tcl/bigip-bq-check-002-tmm.md) · [check-002-cli](../../tcl/bigip-bq-check-002-cli.md) · [check-002-iapp](../../tcl/bigip-bq-check-002-iapp.md) · [check-002-icall](../../tcl/bigip-bq-check-002-icall.md) · [check-002-tclsh84](../../tcl/bigip-bq-check-002-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-002-tmm](../../tcl/bigip-bq-check-002-tmm.md) · [check-002-cli](../../tcl/bigip-bq-check-002-cli.md) · [check-002-iapp](../../tcl/bigip-bq-check-002-iapp.md) · [check-002-icall](../../tcl/bigip-bq-check-002-icall.md) · [check-002-tclsh84](../../tcl/bigip-bq-check-002-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-002-tmm](../../tcl/bigip-bq-check-002-tmm.md) · [check-002-cli](../../tcl/bigip-bq-check-002-cli.md) · [check-002-iapp](../../tcl/bigip-bq-check-002-iapp.md) · [check-002-icall](../../tcl/bigip-bq-check-002-icall.md) · [check-002-tclsh84](../../tcl/bigip-bq-check-002-tclsh84.md) |

All evidence files for this question:

- [check-002-cli](../../tcl/bigip-bq-check-002-cli.md)
- [check-002-iapp](../../tcl/bigip-bq-check-002-iapp.md)
- [check-002-icall](../../tcl/bigip-bq-check-002-icall.md)
- [check-002-tclsh84](../../tcl/bigip-bq-check-002-tclsh84.md)
- [check-002-tmm](../../tcl/bigip-bq-check-002-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-002:

````markdown
#### BIGIP-NAME-002 — Current namespace before global; absolute name bypasses the current namespace

- **Question.** Does a bare command name resolve in the current namespace first and an absolute name only in the named namespace?
- **Why the toolchain needs it.** Selects the candidate order in `resolve_command_with` and `command_resolution_candidates` (`rust/tcl-syntax/src/naming.rs`). `NativeNameProtocol::for_point` (`rust/tcl-syntax/src/naming/native.rs`) returns `None` for `Family::F5Tcl` and `Family::F5Irules`, so the 8.4 order is an assumption for F5.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: current namespace wins (`current-before-global` in `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-0.md` and siblings). Absolute bypass measured in TMM only (`…-RULE_INIT-1.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-002
    set bnc_obs {
        def  {namespace eval ::bnq2 {}; proc ::bnq2::bnq2p {} {return NS}; proc ::bnq2p {} {return GLOBAL}; list}
        rel  {namespace eval ::bnq2 {bnq2p}}
        abs  {namespace eval ::bnq2 {::bnq2p}}
        glob {bnq2p}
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
| `rel` | `0` `NS` | V-cmd | same |
| `abs` | `0` `GLOBAL` | V-cmd | same |
| `glob` | `0` `GLOBAL` | V-cmd | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
