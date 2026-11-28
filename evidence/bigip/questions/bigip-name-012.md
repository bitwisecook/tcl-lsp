# BIGIP-NAME-012: Is an alias created at the written qualified name (creating a missing namespace), and is a relative target resolved from the global namespace when the alias is invoked?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-012
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::alias_publication_input`, `alias_publication_slot` and `alias_target_string_precedes_capture` (`rust/tcl-syntax/src/naming/native.rs`).

## What is needed

Is an alias created at the written qualified name (creating a missing namespace), and is a relative target resolved from the global namespace when the alias is invoked?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-012-tmm](../../tcl/bigip-bq-check-012-tmm.md) · [check-012-cli](../../tcl/bigip-bq-check-012-cli.md) · [check-012-iapp](../../tcl/bigip-bq-check-012-iapp.md) · [check-012-icall](../../tcl/bigip-bq-check-012-icall.md) · [check-012-tclsh84](../../tcl/bigip-bq-check-012-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-012-tmm](../../tcl/bigip-bq-check-012-tmm.md) · [check-012-cli](../../tcl/bigip-bq-check-012-cli.md) · [check-012-iapp](../../tcl/bigip-bq-check-012-iapp.md) · [check-012-icall](../../tcl/bigip-bq-check-012-icall.md) · [check-012-tclsh84](../../tcl/bigip-bq-check-012-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-012-tmm](../../tcl/bigip-bq-check-012-tmm.md) · [check-012-cli](../../tcl/bigip-bq-check-012-cli.md) · [check-012-iapp](../../tcl/bigip-bq-check-012-iapp.md) · [check-012-icall](../../tcl/bigip-bq-check-012-icall.md) · [check-012-tclsh84](../../tcl/bigip-bq-check-012-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-012-tmm](../../tcl/bigip-bq-check-012-tmm.md) · [check-012-cli](../../tcl/bigip-bq-check-012-cli.md) · [check-012-iapp](../../tcl/bigip-bq-check-012-iapp.md) · [check-012-icall](../../tcl/bigip-bq-check-012-icall.md) · [check-012-tclsh84](../../tcl/bigip-bq-check-012-tclsh84.md) |

All evidence files for this question:

- [check-012-cli](../../tcl/bigip-bq-check-012-cli.md)
- [check-012-iapp](../../tcl/bigip-bq-check-012-iapp.md)
- [check-012-icall](../../tcl/bigip-bq-check-012-icall.md)
- [check-012-tclsh84](../../tcl/bigip-bq-check-012-tclsh84.md)
- [check-012-tmm](../../tcl/bigip-bq-check-012-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-012:

````markdown
#### BIGIP-NAME-012 — `interp alias` names and target anchoring

- **Question.** Is an alias created at the written qualified name (creating a missing namespace), and is a relative target resolved from the global namespace when the alias is invoked?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::alias_publication_input`, `alias_publication_slot` and `alias_target_string_precedes_capture` (`rust/tcl-syntax/src/naming/native.rs`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM: relative target anchored at `::` (`alias-target-global-anchor`); missing destination namespace accepted and description returned in all seven contexts (`alias-destination-missing-parent`, `alias-describe-prefix`). `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-10.md`, `…-11.md`.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-012
    set bnc_obs {
        def    {namespace eval ::bnq12 {}; proc ::bnq12::bnq12t {args} {return [list LOCAL $args]}; proc ::bnq12t {args} {return [list GLOBAL $args]}; list}
        mk     {interp alias {} ::bnq12::a {} ::bnq12::bnq12t fixed}
        call   {::bnq12::a x}
        query  {interp alias {} ::bnq12::a}
        anchor {namespace eval ::bnq12 {interp alias {} ::bnq12::b {} bnq12t}; namespace eval ::bnq12 {::bnq12::b}}
        newns  {interp alias {} ::bnq12new::c {} ::bnq12t; list [namespace exists ::bnq12new] [::bnq12new::c]}
        gone   {interp alias {} ::bnq12::a {}; namespace which -command ::bnq12::a}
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
| `mk` | `0` `::bnq12::a` | S | same |
| `call` | `0` `LOCAL {fixed x}` | S | same |
| `query` | `0` `::bnq12::bnq12t fixed` | S | same |
| `anchor` | `0` `GLOBAL {}` | S | same |
| `newns` | `0` `1 {GLOBAL {}}` | to be confirmed with tclsh8.4 | same |
| `gone` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
