# BIGIP-NAME-020: Does `namespace exists` accept relative names, colon runs and trailing colons?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-020
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Namespace addresses go through `NativeNameProtocol::namespace_address_input` (`rust/tcl-syntax/src/naming/native.rs`); the probe harnesses in this document also rely on this command.

## What is needed

Does `namespace exists` accept relative names, colon runs and trailing colons?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-020-tmm](../../tcl/bigip-bq-check-020-tmm.md) · [check-020-cli](../../tcl/bigip-bq-check-020-cli.md) · [check-020-iapp](../../tcl/bigip-bq-check-020-iapp.md) · [check-020-icall](../../tcl/bigip-bq-check-020-icall.md) · [check-020-tclsh84](../../tcl/bigip-bq-check-020-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-020-tmm](../../tcl/bigip-bq-check-020-tmm.md) · [check-020-cli](../../tcl/bigip-bq-check-020-cli.md) · [check-020-iapp](../../tcl/bigip-bq-check-020-iapp.md) · [check-020-icall](../../tcl/bigip-bq-check-020-icall.md) · [check-020-tclsh84](../../tcl/bigip-bq-check-020-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-020-tmm](../../tcl/bigip-bq-check-020-tmm.md) · [check-020-cli](../../tcl/bigip-bq-check-020-cli.md) · [check-020-iapp](../../tcl/bigip-bq-check-020-iapp.md) · [check-020-icall](../../tcl/bigip-bq-check-020-icall.md) · [check-020-tclsh84](../../tcl/bigip-bq-check-020-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-020-tmm](../../tcl/bigip-bq-check-020-tmm.md) · [check-020-cli](../../tcl/bigip-bq-check-020-cli.md) · [check-020-iapp](../../tcl/bigip-bq-check-020-iapp.md) · [check-020-icall](../../tcl/bigip-bq-check-020-icall.md) · [check-020-tclsh84](../../tcl/bigip-bq-check-020-tclsh84.md) |

All evidence files for this question:

- [check-020-cli](../../tcl/bigip-bq-check-020-cli.md)
- [check-020-iapp](../../tcl/bigip-bq-check-020-iapp.md)
- [check-020-icall](../../tcl/bigip-bq-check-020-icall.md)
- [check-020-tclsh84](../../tcl/bigip-bq-check-020-tclsh84.md)
- [check-020-tmm](../../tcl/bigip-bq-check-020-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-020:

````markdown
#### BIGIP-NAME-020 — `namespace exists`

- **Question.** Does `namespace exists` accept relative names, colon runs and trailing colons?
- **Why the toolchain needs it.** Namespace addresses go through `NativeNameProtocol::namespace_address_input` (`rust/tcl-syntax/src/naming/native.rs`); the probe harnesses in this document also rely on this command.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: `namespace exists` is used by every recorded probe guard in all contexts; odd spellings not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-020
    set bnc_obs {
        ex {list [namespace exists ::] [namespace exists ::bnq20] [namespace eval ::bnq20::k {}] [namespace exists ::bnq20::k] [namespace exists bnq20] [namespace exists ::bnq20:::k] [namespace exists ::bnq20::k::]}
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
| `ex` | `0` `1 0 {} 1 1 1 1` | V-ns (existence rows); S for the colon spellings | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
