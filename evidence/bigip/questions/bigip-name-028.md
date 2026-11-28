# BIGIP-NAME-028: Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-028
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::variable_alias_local_input` (`rust/tcl-syntax/src/naming/native.rs`); iRules rely on `global static::x`-style declarations.

## What is needed

Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-028-tmm](../../tcl/bigip-bq-check-028-tmm.md) · [check-028-cli](../../tcl/bigip-bq-check-028-cli.md) · [check-028-iapp](../../tcl/bigip-bq-check-028-iapp.md) · [check-028-icall](../../tcl/bigip-bq-check-028-icall.md) · [check-028-tclsh84](../../tcl/bigip-bq-check-028-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-028-tmm](../../tcl/bigip-bq-check-028-tmm.md) · [check-028-cli](../../tcl/bigip-bq-check-028-cli.md) · [check-028-iapp](../../tcl/bigip-bq-check-028-iapp.md) · [check-028-icall](../../tcl/bigip-bq-check-028-icall.md) · [check-028-tclsh84](../../tcl/bigip-bq-check-028-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-028-tmm](../../tcl/bigip-bq-check-028-tmm.md) · [check-028-cli](../../tcl/bigip-bq-check-028-cli.md) · [check-028-iapp](../../tcl/bigip-bq-check-028-iapp.md) · [check-028-icall](../../tcl/bigip-bq-check-028-icall.md) · [check-028-tclsh84](../../tcl/bigip-bq-check-028-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-028-tmm](../../tcl/bigip-bq-check-028-tmm.md) · [check-028-cli](../../tcl/bigip-bq-check-028-cli.md) · [check-028-iapp](../../tcl/bigip-bq-check-028-iapp.md) · [check-028-icall](../../tcl/bigip-bq-check-028-icall.md) · [check-028-tclsh84](../../tcl/bigip-bq-check-028-tclsh84.md) |

All evidence files for this question:

- [check-028-cli](../../tcl/bigip-bq-check-028-cli.md)
- [check-028-iapp](../../tcl/bigip-bq-check-028-iapp.md)
- [check-028-icall](../../tcl/bigip-bq-check-028-icall.md)
- [check-028-tclsh84](../../tcl/bigip-bq-check-028-tclsh84.md)
- [check-028-tmm](../../tcl/bigip-bq-check-028-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-028:

````markdown
#### BIGIP-NAME-028 — The `global` command with plain and qualified names

- **Question.** Does `global` link a local to the global variable, and does a qualified argument create a local named after the tail?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::variable_alias_local_input` (`rust/tcl-syntax/src/naming/native.rs`); iRules rely on `global static::x`-style declarations.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST: `global name` links (`evidence/tcl/bigip-r2286c-dynamic-global-alias.md`); `global static::x` creates local `x` (`…-dynamic-static-global-link.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-028
    set bnc_obs {
        def      {set ::bnq28g G; namespace eval ::bnq28 {variable v NS}; list}
        plain    {proc ::bnq28::p {} {global bnq28g; return $bnq28g}; ::bnq28::p}
        qual     {proc ::bnq28q {} {global ::bnq28::v; return $v}; ::bnq28q}
        relq     {proc ::bnq28r {} {global bnq28::v; return $v}; ::bnq28r}
        new      {proc ::bnq28s {} {global bnq28new; set bnq28new 1}; ::bnq28s; info exists ::bnq28new}
        toplevel {global bnq28g; set bnq28g}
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
| `plain` | `0` `G` | V-var | same |
| `qual` | `0` `NS` | S | same |
| `relq` | `0` `NS` | S | same |
| `new` | `0` `1` | S | same |
| `toplevel` | `0` `G` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
