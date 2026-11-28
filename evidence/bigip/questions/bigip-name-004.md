# BIGIP-NAME-004: Is `ns::cmd` tried under the current namespace, then under `::`, and does an existing but empty qualifier namespace fail to commit the lookup?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-004
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects the two-base expansion in `command_lookup_bases` / `command_resolution_candidates` (`rust/tcl-syntax/src/naming.rs`).

## What is needed

Is `ns::cmd` tried under the current namespace, then under `::`, and does an existing but empty qualifier namespace fail to commit the lookup?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-004-tmm](../../tcl/bigip-bq-check-004-tmm.md) · [check-004-cli](../../tcl/bigip-bq-check-004-cli.md) · [check-004-iapp](../../tcl/bigip-bq-check-004-iapp.md) · [check-004-icall](../../tcl/bigip-bq-check-004-icall.md) · [check-004-tclsh84](../../tcl/bigip-bq-check-004-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-004-tmm](../../tcl/bigip-bq-check-004-tmm.md) · [check-004-cli](../../tcl/bigip-bq-check-004-cli.md) · [check-004-iapp](../../tcl/bigip-bq-check-004-iapp.md) · [check-004-icall](../../tcl/bigip-bq-check-004-icall.md) · [check-004-tclsh84](../../tcl/bigip-bq-check-004-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-004-tmm](../../tcl/bigip-bq-check-004-tmm.md) · [check-004-cli](../../tcl/bigip-bq-check-004-cli.md) · [check-004-iapp](../../tcl/bigip-bq-check-004-iapp.md) · [check-004-icall](../../tcl/bigip-bq-check-004-icall.md) · [check-004-tclsh84](../../tcl/bigip-bq-check-004-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-004-tmm](../../tcl/bigip-bq-check-004-tmm.md) · [check-004-cli](../../tcl/bigip-bq-check-004-cli.md) · [check-004-iapp](../../tcl/bigip-bq-check-004-iapp.md) · [check-004-icall](../../tcl/bigip-bq-check-004-icall.md) · [check-004-tclsh84](../../tcl/bigip-bq-check-004-tclsh84.md) |

All evidence files for this question:

- [check-004-cli](../../tcl/bigip-bq-check-004-cli.md)
- [check-004-iapp](../../tcl/bigip-bq-check-004-iapp.md)
- [check-004-icall](../../tcl/bigip-bq-check-004-icall.md)
- [check-004-tclsh84](../../tcl/bigip-bq-check-004-tclsh84.md)
- [check-004-tmm](../../tcl/bigip-bq-check-004-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-004:

````markdown
#### BIGIP-NAME-004 — Relative-qualified command names

- **Question.** Is `ns::cmd` tried under the current namespace, then under `::`, and does an existing but empty qualifier namespace fail to commit the lookup?
- **Why the toolchain needs it.** Selects the two-base expansion in `command_lookup_bases` / `command_resolution_candidates` (`rust/tcl-syntax/src/naming.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: falls through to the global qualifier (`relative-qualifier-missing-target`, `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-0.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-004
    set bnc_obs {
        def  {namespace eval ::bnq4::bnq4in {}; namespace eval ::bnq4in {}; proc ::bnq4::bnq4in::p {} {return NESTED}; proc ::bnq4in::p {} {return ROOTED}; proc ::bnq4in::q {} {return ROOTQ}; list}
        near {namespace eval ::bnq4 {bnq4in::p}}
        far  {namespace eval ::bnq4 {bnq4in::q}}
        none {namespace eval ::bnq4 {bnq4in::z}}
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
| `near` | `0` `NESTED` | V-cmd | same |
| `far` | `0` `ROOTQ` | V-cmd | same |
| `none` | `1` `invalid command name "bnq4in::z"` | V-cmd | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
