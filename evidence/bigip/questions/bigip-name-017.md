# BIGIP-NAME-017: Does `namespace eval` create every missing level, collapse colon runs and ignore trailing colons?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-017
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::namespace_address_input` and `namespace_creation_reuses_parent` (`rust/tcl-syntax/src/naming/native.rs`); the colon-normalisation rows of `namespace_op_vectors.txt` state the 8.4 answer.

## What is needed

Does `namespace eval` create every missing level, collapse colon runs and ignore trailing colons?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-017-tmm](../../tcl/bigip-bq-check-017-tmm.md) · [check-017-cli](../../tcl/bigip-bq-check-017-cli.md) · [check-017-iapp](../../tcl/bigip-bq-check-017-iapp.md) · [check-017-icall](../../tcl/bigip-bq-check-017-icall.md) · [check-017-tclsh84](../../tcl/bigip-bq-check-017-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-017-tmm](../../tcl/bigip-bq-check-017-tmm.md) · [check-017-cli](../../tcl/bigip-bq-check-017-cli.md) · [check-017-iapp](../../tcl/bigip-bq-check-017-iapp.md) · [check-017-icall](../../tcl/bigip-bq-check-017-icall.md) · [check-017-tclsh84](../../tcl/bigip-bq-check-017-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-017-tmm](../../tcl/bigip-bq-check-017-tmm.md) · [check-017-cli](../../tcl/bigip-bq-check-017-cli.md) · [check-017-iapp](../../tcl/bigip-bq-check-017-iapp.md) · [check-017-icall](../../tcl/bigip-bq-check-017-icall.md) · [check-017-tclsh84](../../tcl/bigip-bq-check-017-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-017-tmm](../../tcl/bigip-bq-check-017-tmm.md) · [check-017-cli](../../tcl/bigip-bq-check-017-cli.md) · [check-017-iapp](../../tcl/bigip-bq-check-017-iapp.md) · [check-017-icall](../../tcl/bigip-bq-check-017-icall.md) · [check-017-tclsh84](../../tcl/bigip-bq-check-017-tclsh84.md) |

All evidence files for this question:

- [check-017-cli](../../tcl/bigip-bq-check-017-cli.md)
- [check-017-iapp](../../tcl/bigip-bq-check-017-iapp.md)
- [check-017-icall](../../tcl/bigip-bq-check-017-icall.md)
- [check-017-tclsh84](../../tcl/bigip-bq-check-017-tclsh84.md)
- [check-017-tmm](../../tcl/bigip-bq-check-017-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-017:

````markdown
#### BIGIP-NAME-017 — `namespace eval` creation and name normalisation

- **Question.** Does `namespace eval` create every missing level, collapse colon runs and ignore trailing colons?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::namespace_address_input` and `namespace_creation_reuses_parent` (`rust/tcl-syntax/src/naming/native.rs`); the colon-normalisation rows of `namespace_op_vectors.txt` state the 8.4 answer.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: dynamic `namespace eval ::a::b {}` works in all contexts; normalised spellings not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-017
    set bnc_obs {
        deep  {namespace eval ::bnq17::a::b {namespace current}}
        kids  {lsort [namespace children ::bnq17]}
        run   {namespace eval :::bnq17x::::y {namespace current}}
        trail {namespace eval bnq17z::: {namespace current}}
        rel   {namespace eval ::bnq17 {namespace eval c::d {namespace current}}}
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
| `deep` | `0` `::bnq17::a::b` | V-ns | same |
| `kids` | `0` `::bnq17::a` | V-ns | same |
| `run` | `0` `::bnq17x::y` | V-ns (`:::test_ns_1::::foo`) | same |
| `trail` | `0` `::bnq17z` | V-ns (`test_ns_7:::`) | same |
| `rel` | `0` `::bnq17::c::d` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
