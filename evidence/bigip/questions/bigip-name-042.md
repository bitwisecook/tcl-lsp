# BIGIP-NAME-042: Do the proc introspection commands accept qualified names and patterns, and which spelling does `info procs` return?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-042
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`).

## What is needed

Do the proc introspection commands accept qualified names and patterns, and which spelling does `info procs` return?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-042-tmm](../../tcl/bigip-bq-check-042-tmm.md) · [check-042-cli](../../tcl/bigip-bq-check-042-cli.md) · [check-042-iapp](../../tcl/bigip-bq-check-042-iapp.md) · [check-042-icall](../../tcl/bigip-bq-check-042-icall.md) · [check-042-tclsh84](../../tcl/bigip-bq-check-042-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-042-tmm](../../tcl/bigip-bq-check-042-tmm.md) · [check-042-cli](../../tcl/bigip-bq-check-042-cli.md) · [check-042-iapp](../../tcl/bigip-bq-check-042-iapp.md) · [check-042-icall](../../tcl/bigip-bq-check-042-icall.md) · [check-042-tclsh84](../../tcl/bigip-bq-check-042-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-042-tmm](../../tcl/bigip-bq-check-042-tmm.md) · [check-042-cli](../../tcl/bigip-bq-check-042-cli.md) · [check-042-iapp](../../tcl/bigip-bq-check-042-iapp.md) · [check-042-icall](../../tcl/bigip-bq-check-042-icall.md) · [check-042-tclsh84](../../tcl/bigip-bq-check-042-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-042-tmm](../../tcl/bigip-bq-check-042-tmm.md) · [check-042-cli](../../tcl/bigip-bq-check-042-cli.md) · [check-042-iapp](../../tcl/bigip-bq-check-042-iapp.md) · [check-042-icall](../../tcl/bigip-bq-check-042-icall.md) · [check-042-tclsh84](../../tcl/bigip-bq-check-042-tclsh84.md) |

All evidence files for this question:

- [check-042-cli](../../tcl/bigip-bq-check-042-cli.md)
- [check-042-iapp](../../tcl/bigip-bq-check-042-iapp.md)
- [check-042-icall](../../tcl/bigip-bq-check-042-icall.md)
- [check-042-tclsh84](../../tcl/bigip-bq-check-042-tclsh84.md)
- [check-042-tmm](../../tcl/bigip-bq-check-042-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-042:

````markdown
#### BIGIP-NAME-042 — `info procs`, `info args`, `info body`, `info default` with qualified names

- **Question.** Do the proc introspection commands accept qualified names and patterns, and which spelling does `info procs` return?
- **Why the toolchain needs it.** Drives `original_script_command_inventory_support` (`rust/tcl-syntax/src/naming/script_command_inventory.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: `info procs ::ns::name` and `info body ::ns::name` work in TMM; a missing proc gives `"…" isn't a procedure` in all contexts (`namespace-definition-owner`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-042
    set bnc_obs {
        def     {namespace eval ::bnq42 {}; proc ::bnq42::p {a {b 2} args} {return body}; proc ::bnq42g {x} {return g}; list}
        procs   {lsort [info procs ::bnq42::*]}
        bare    {list [info procs bnq42g] [info procs ::bnq42g]}
        inns    {namespace eval ::bnq42 {info procs p}}
        args    {info args ::bnq42::p}
        body    {info body ::bnq42::p}
        deflt   {list [info default ::bnq42::p b d] $d}
        notproc {info body ::bnq42::none}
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
| `procs` | `0` `::bnq42::p` | to be confirmed with tclsh8.4 | same |
| `bare` | `0` `bnq42g ::bnq42g` | to be confirmed with tclsh8.4 | same |
| `inns` | `0` `p` | S | same |
| `args` | `0` `a b args` | S | same |
| `body` | `0` `return body` | S | same |
| `deflt` | `0` `1 2` | S | same |
| `notproc` | `1` `"::bnq42::none" isn't a procedure` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
