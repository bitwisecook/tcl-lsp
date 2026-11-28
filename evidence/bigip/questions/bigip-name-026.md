# BIGIP-NAME-026: Inside `namespace eval`, does an unqualified read fall back to the global variable, does a write to an existing global go through to it, and is a new variable created in the namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-026
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

This is the TIP 278 axis (`8.4-8.6` against `9.0+` columns in `variable_resolution_vectors.txt`), selected through `tcl_dialect::VariableLookupPolicy` and `source_variable_name_is_frame_local` (`rust/tcl-syntax/src/naming.rs`). F5 is assumed to keep the 8.x fallback.

## What is needed

Inside `namespace eval`, does an unqualified read fall back to the global variable, does a write to an existing global go through to it, and is a new variable created in the namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-026-tmm](../../tcl/bigip-bq-check-026-tmm.md) · [check-026-cli](../../tcl/bigip-bq-check-026-cli.md) · [check-026-iapp](../../tcl/bigip-bq-check-026-iapp.md) · [check-026-icall](../../tcl/bigip-bq-check-026-icall.md) · [check-026-tclsh84](../../tcl/bigip-bq-check-026-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-026-tmm](../../tcl/bigip-bq-check-026-tmm.md) · [check-026-cli](../../tcl/bigip-bq-check-026-cli.md) · [check-026-iapp](../../tcl/bigip-bq-check-026-iapp.md) · [check-026-icall](../../tcl/bigip-bq-check-026-icall.md) · [check-026-tclsh84](../../tcl/bigip-bq-check-026-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-026-tmm](../../tcl/bigip-bq-check-026-tmm.md) · [check-026-cli](../../tcl/bigip-bq-check-026-cli.md) · [check-026-iapp](../../tcl/bigip-bq-check-026-iapp.md) · [check-026-icall](../../tcl/bigip-bq-check-026-icall.md) · [check-026-tclsh84](../../tcl/bigip-bq-check-026-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-026-tmm](../../tcl/bigip-bq-check-026-tmm.md) · [check-026-cli](../../tcl/bigip-bq-check-026-cli.md) · [check-026-iapp](../../tcl/bigip-bq-check-026-iapp.md) · [check-026-icall](../../tcl/bigip-bq-check-026-icall.md) · [check-026-tclsh84](../../tcl/bigip-bq-check-026-tclsh84.md) |

All evidence files for this question:

- [check-026-cli](../../tcl/bigip-bq-check-026-cli.md)
- [check-026-iapp](../../tcl/bigip-bq-check-026-iapp.md)
- [check-026-icall](../../tcl/bigip-bq-check-026-icall.md)
- [check-026-tclsh84](../../tcl/bigip-bq-check-026-tclsh84.md)
- [check-026-tmm](../../tcl/bigip-bq-check-026-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-026:

````markdown
#### BIGIP-NAME-026 — Unqualified variables inside `namespace eval`: global fallback and creation

- **Question.** Inside `namespace eval`, does an unqualified read fall back to the global variable, does a write to an existing global go through to it, and is a new variable created in the namespace?
- **Why the toolchain needs it.** This is the TIP 278 axis (`8.4-8.6` against `9.0+` columns in `variable_resolution_vectors.txt`), selected through `tcl_dialect::VariableLookupPolicy` and `source_variable_name_is_frame_local` (`rust/tcl-syntax/src/naming.rs`). F5 is assumed to keep the 8.x fallback.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: read and `info exists` fall back to the global; a write did not create a namespace variable (`namespace-missing-read-global-fallback`, `namespace-exists-global-fallback`, `namespace-missing-write-local`, `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-3.md`, `…-4.md`). Creation of a new variable from an event frame differs in TMM; see BIGIP-NAME-051.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-026
    set bnc_obs {
        def    {set ::bnq26g GLOBAL; namespace eval ::bnq26 {}; list}
        read   {namespace eval ::bnq26 {set bnq26g}}
        exists {namespace eval ::bnq26 {info exists bnq26g}}
        which  {namespace eval ::bnq26 {namespace which -variable bnq26g}}
        write  {namespace eval ::bnq26 {set bnq26g CHANGED}; list $::bnq26g [info exists ::bnq26::bnq26g]}
        create {namespace eval ::bnq26 {set bnq26new 1}; list [info exists ::bnq26::bnq26new] [info exists ::bnq26new]}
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
| `read` | `0` `GLOBAL` | V-var | 9.0: `1` `can't read "bnq26g": no such variable` |
| `exists` | `0` `1` | V-var | 9.0: `0` |
| `which` | `0` `::bnq26g` | V-var | 9.0: empty |
| `write` | `0` `CHANGED 0` | V-var | 9.0: `GLOBAL 1` |
| `create` | `0` `1 0` | V-var | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
