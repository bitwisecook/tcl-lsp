# BIGIP-NAME-005: Does a run of two or more colons act as one separator wherever it appears in a command name?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-005
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `written_separator_extent`, `written_command_parts` and `canonical_written_command` (`rust/tcl-syntax/src/naming.rs`), which collapse a written run to one separator.

## What is needed

Does a run of two or more colons act as one separator wherever it appears in a command name?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-005-tmm](../../tcl/bigip-bq-check-005-tmm.md) · [check-005-cli](../../tcl/bigip-bq-check-005-cli.md) · [check-005-iapp](../../tcl/bigip-bq-check-005-iapp.md) · [check-005-icall](../../tcl/bigip-bq-check-005-icall.md) · [check-005-tclsh84](../../tcl/bigip-bq-check-005-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-005-tmm](../../tcl/bigip-bq-check-005-tmm.md) · [check-005-cli](../../tcl/bigip-bq-check-005-cli.md) · [check-005-iapp](../../tcl/bigip-bq-check-005-iapp.md) · [check-005-icall](../../tcl/bigip-bq-check-005-icall.md) · [check-005-tclsh84](../../tcl/bigip-bq-check-005-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-005-tmm](../../tcl/bigip-bq-check-005-tmm.md) · [check-005-cli](../../tcl/bigip-bq-check-005-cli.md) · [check-005-iapp](../../tcl/bigip-bq-check-005-iapp.md) · [check-005-icall](../../tcl/bigip-bq-check-005-icall.md) · [check-005-tclsh84](../../tcl/bigip-bq-check-005-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-005-tmm](../../tcl/bigip-bq-check-005-tmm.md) · [check-005-cli](../../tcl/bigip-bq-check-005-cli.md) · [check-005-iapp](../../tcl/bigip-bq-check-005-iapp.md) · [check-005-icall](../../tcl/bigip-bq-check-005-icall.md) · [check-005-tclsh84](../../tcl/bigip-bq-check-005-tclsh84.md) |

All evidence files for this question:

- [check-005-cli](../../tcl/bigip-bq-check-005-cli.md)
- [check-005-iapp](../../tcl/bigip-bq-check-005-iapp.md)
- [check-005-icall](../../tcl/bigip-bq-check-005-icall.md)
- [check-005-tclsh84](../../tcl/bigip-bq-check-005-tclsh84.md)
- [check-005-tmm](../../tcl/bigip-bq-check-005-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-005:

````markdown
#### BIGIP-NAME-005 — Runs of colons inside command names

- **Question.** Does a run of two or more colons act as one separator wherever it appears in a command name?
- **Why the toolchain needs it.** Selects `written_separator_extent`, `written_command_parts` and `canonical_written_command` (`rust/tcl-syntax/src/naming.rs`), which collapse a written run to one separator.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: `::ns:::p` reaches `::ns::p` (`colon-run-and-empty-tail`, `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-1.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-005
    set bnc_obs {
        def    {namespace eval ::bnq5 {}; proc ::bnq5::p {} {return P}; list}
        triple {::bnq5:::p}
        many   {:::::bnq5::::p}
        relrun {bnq5:::p}
        innsev {namespace eval ::bnq5 {:::bnq5:::p}}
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
| `triple` | `0` `P` | V-cmd (`a:::b`) | same |
| `many` | `0` `P` | to be confirmed with tclsh8.4 | same |
| `relrun` | `0` `P` | V-cmd | same |
| `innsev` | `0` `P` | to be confirmed with tclsh8.4 | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
