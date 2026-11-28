# BIGIP-NAME-011: Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-011
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::rename_source_input`, `rename_destination_slot` and `rename_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-011-tmm](../../tcl/bigip-bq-check-011-tmm.md) · [check-011-cli](../../tcl/bigip-bq-check-011-cli.md) · [check-011-iapp](../../tcl/bigip-bq-check-011-iapp.md) · [check-011-icall](../../tcl/bigip-bq-check-011-icall.md) · [check-011-tclsh84](../../tcl/bigip-bq-check-011-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-011-tmm](../../tcl/bigip-bq-check-011-tmm.md) · [check-011-cli](../../tcl/bigip-bq-check-011-cli.md) · [check-011-iapp](../../tcl/bigip-bq-check-011-iapp.md) · [check-011-icall](../../tcl/bigip-bq-check-011-icall.md) · [check-011-tclsh84](../../tcl/bigip-bq-check-011-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-011-tmm](../../tcl/bigip-bq-check-011-tmm.md) · [check-011-cli](../../tcl/bigip-bq-check-011-cli.md) · [check-011-iapp](../../tcl/bigip-bq-check-011-iapp.md) · [check-011-icall](../../tcl/bigip-bq-check-011-icall.md) · [check-011-tclsh84](../../tcl/bigip-bq-check-011-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-011-tmm](../../tcl/bigip-bq-check-011-tmm.md) · [check-011-cli](../../tcl/bigip-bq-check-011-cli.md) · [check-011-iapp](../../tcl/bigip-bq-check-011-iapp.md) · [check-011-icall](../../tcl/bigip-bq-check-011-icall.md) · [check-011-tclsh84](../../tcl/bigip-bq-check-011-tclsh84.md) |

All evidence files for this question:

- [check-011-cli](../../tcl/bigip-bq-check-011-cli.md)
- [check-011-iapp](../../tcl/bigip-bq-check-011-iapp.md)
- [check-011-icall](../../tcl/bigip-bq-check-011-icall.md)
- [check-011-tclsh84](../../tcl/bigip-bq-check-011-tclsh84.md)
- [check-011-tmm](../../tcl/bigip-bq-check-011-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-011:

````markdown
#### BIGIP-NAME-011 — `rename` to and from qualified names

- **Question.** Does `rename` move a command between namespaces, create a missing destination namespace, and report the three failure messages?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::rename_source_input`, `rename_destination_slot` and `rename_diagnostic` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: a renamed proc runs in its destination namespace (`rename-procedure-namespace`); `can't rename to "…": command already exists` (`error-rename-conflict`). `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-12.md`, `…-18.md`.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-011
    set bnc_obs {
        def     {namespace eval ::bnq11a {variable v A}; namespace eval ::bnq11b {variable v B}; proc ::bnq11a::p {} {variable v; return $v}; proc ::bnq11a::s {} {return S}; list}
        move    {rename ::bnq11a::p ::bnq11b::q; list [::bnq11b::q] [namespace which -command ::bnq11a::p]}
        toexist {rename ::bnq11b::q ::bnq11a::s}
        nosrc   {rename ::bnq11a::none ::bnq11a::t}
        delmiss {rename ::bnq11a::none {}}
        tonew   {rename ::bnq11a::s ::bnq11new::r; list [namespace exists ::bnq11new] [namespace which -command ::bnq11new::r]}
        delete  {rename ::bnq11b::q {}; namespace which -command ::bnq11b::q}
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
| `move` | `0` `B {}` | T84 (`wiki-rename-1`: a renamed proc runs in its destination namespace) | same |
| `toexist` | `1` `can't rename to "::bnq11a::s": command already exists` | N (`rename_diagnostic`) | same |
| `nosrc` | `1` `can't rename "::bnq11a::none": command doesn't exist` | N | same |
| `delmiss` | `1` `can't delete "::bnq11a::none": command doesn't exist` | N | same |
| `tonew` | `0` `1 ::bnq11new::r` | to be confirmed with tclsh8.4 | same |
| `delete` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
