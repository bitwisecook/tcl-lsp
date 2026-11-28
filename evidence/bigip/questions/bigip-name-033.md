# BIGIP-NAME-033: Which spellings do the variable inventory commands accept and return?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-033
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Drives `NativeNameProtocol::namespace_variable_query_input` (`rust/tcl-syntax/src/naming/native.rs`) and `original_namespace_variable_snapshot_support` (`rust/tcl-syntax/src/naming/script_namespace_snapshot.rs`).

## What is needed

Which spellings do the variable inventory commands accept and return?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `globals` (F5 `0\|bnq33g {} {}`, control `0\|bnq33g bnq33g {}`) | [check-033-tmm](../../tcl/bigip-bq-check-033-tmm.md) · [check-033-cli](../../tcl/bigip-bq-check-033-cli.md) · [check-033-iapp](../../tcl/bigip-bq-check-033-iapp.md) · [check-033-icall](../../tcl/bigip-bq-check-033-icall.md) · [check-033-tclsh84](../../tcl/bigip-bq-check-033-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `globals` (F5 `0\|bnq33g {} {}`, control `0\|bnq33g bnq33g {}`) | [check-033-tmm](../../tcl/bigip-bq-check-033-tmm.md) · [check-033-cli](../../tcl/bigip-bq-check-033-cli.md) · [check-033-iapp](../../tcl/bigip-bq-check-033-iapp.md) · [check-033-icall](../../tcl/bigip-bq-check-033-icall.md) · [check-033-tclsh84](../../tcl/bigip-bq-check-033-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `globals` (F5 `0\|bnq33g {} {}`, control `0\|bnq33g bnq33g {}`) | [check-033-tmm](../../tcl/bigip-bq-check-033-tmm.md) · [check-033-cli](../../tcl/bigip-bq-check-033-cli.md) · [check-033-iapp](../../tcl/bigip-bq-check-033-iapp.md) · [check-033-icall](../../tcl/bigip-bq-check-033-icall.md) · [check-033-tclsh84](../../tcl/bigip-bq-check-033-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `globals` (F5 `0\|bnq33g {} {}`, control `0\|bnq33g bnq33g {}`) | [check-033-tmm](../../tcl/bigip-bq-check-033-tmm.md) · [check-033-cli](../../tcl/bigip-bq-check-033-cli.md) · [check-033-iapp](../../tcl/bigip-bq-check-033-iapp.md) · [check-033-icall](../../tcl/bigip-bq-check-033-icall.md) · [check-033-tclsh84](../../tcl/bigip-bq-check-033-tclsh84.md) |

All evidence files for this question:

- [check-033-cli](../../tcl/bigip-bq-check-033-cli.md)
- [check-033-iapp](../../tcl/bigip-bq-check-033-iapp.md)
- [check-033-icall](../../tcl/bigip-bq-check-033-icall.md)
- [check-033-tclsh84](../../tcl/bigip-bq-check-033-tclsh84.md)
- [check-033-tmm](../../tcl/bigip-bq-check-033-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-033:

````markdown
#### BIGIP-NAME-033 — `info exists`, `info vars`, `info globals` with qualified names and patterns

- **Question.** Which spellings do the variable inventory commands accept and return?
- **Why the toolchain needs it.** Drives `NativeNameProtocol::namespace_variable_query_input` (`rust/tcl-syntax/src/naming/native.rs`) and `original_namespace_variable_snapshot_support` (`rust/tcl-syntax/src/naming/script_namespace_snapshot.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: `info vars ::prefix*` and `info exists` on qualified names are used by every recorded probe guard; returned spellings not recorded as a result.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-033
    set bnc_obs {
        def     {namespace eval ::bnq33 {variable bnq33a 1; variable bnq33arr; set bnq33arr(k) 1}; set ::bnq33g 1; list}
        exists  {list [info exists ::bnq33::bnq33a] [info exists bnq33::bnq33a] [info exists ::bnq33::bnq33arr(k)] [info exists ::bnq33::bnq33arr(z)] [info exists ::bnq33::none] [info exists ::bnq33none::x]}
        vars    {lsort [info vars ::bnq33::*]}
        relv    {lsort [info vars bnq33::*]}
        glob    {list [info vars bnq33g] [info vars ::bnq33g]}
        inns    {namespace eval ::bnq33 {lsort [info vars bnq33*]}}
        globals {list [info globals bnq33g] [info globals ::bnq33g] [info globals :bnq33g]}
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
| `exists` | `0` `1 1 1 0 0 0` | S | same |
| `vars` | `0` `::bnq33::bnq33a ::bnq33::bnq33arr` | to be confirmed with tclsh8.4 | same |
| `relv` | `0` `::bnq33::bnq33a ::bnq33::bnq33arr` | to be confirmed with tclsh8.4 | same |
| `glob` | `0` `bnq33g ::bnq33g` | to be confirmed with tclsh8.4 | same |
| `inns` | `0` `bnq33a bnq33arr bnq33g` | to be confirmed with tclsh8.4 | same |
| `globals` | `0` `bnq33g bnq33g {}` | V-ns (`globals` rows) | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |

### 4.5 `$` substitution
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: globals; cli script: globals; iApp: globals; iCall: globals. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. `info globals` with a qualified pattern returns nothing in every F5 context where 8.4.13 matches; treat as 8.4.6 behaviour.

## Still open

Nothing for 21.x.
