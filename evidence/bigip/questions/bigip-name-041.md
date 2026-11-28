# BIGIP-NAME-041: Is a relative `proc` name created in the namespace the `namespace eval` entered?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-041
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

This is the definition-site rule every consumer uses to qualify a proc (`NativeNameProtocol::command_publication_input`). It is already known to differ in the tmsh-hosted contexts, which `BigIpExecutionContext` does not yet express.

## What is needed

Is a relative `proc` name created in the namespace the `namespace eval` entered?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-041-tmm](../../tcl/bigip-bq-check-041-tmm.md) · [check-041-cli](../../tcl/bigip-bq-check-041-cli.md) · [check-041-iapp](../../tcl/bigip-bq-check-041-iapp.md) · [check-041-icall](../../tcl/bigip-bq-check-041-icall.md) · [check-041-tclsh84](../../tcl/bigip-bq-check-041-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `call` (F5 `0\|1 {invalid command name "::bnq41::bnq41p"} 0 ::`, control `0\|0 ::bnq41 1 {invalid command name "::bnq41p"}`), `qualin` (F5 `1\|can't create procedure "bnq41sub::bnq41q": unknown namespace`, control `0\|::bnq41::bnq41sub::bnq41q {} {}`), `where` (F5 `0\|{} ::bnq41p`, control `0\|::bnq41::bnq41p {}`) | [check-041-tmm](../../tcl/bigip-bq-check-041-tmm.md) · [check-041-cli](../../tcl/bigip-bq-check-041-cli.md) · [check-041-iapp](../../tcl/bigip-bq-check-041-iapp.md) · [check-041-icall](../../tcl/bigip-bq-check-041-icall.md) · [check-041-tclsh84](../../tcl/bigip-bq-check-041-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `call` (F5 `0\|1 {invalid command name "::bnq41::bnq41p"} 0 ::`, control `0\|0 ::bnq41 1 {invalid command name "::bnq41p"}`), `qualin` (F5 `1\|can't create procedure "bnq41sub::bnq41q": unknown namespace`, control `0\|::bnq41::bnq41sub::bnq41q {} {}`), `where` (F5 `0\|{} ::bnq41p`, control `0\|::bnq41::bnq41p {}`) | [check-041-tmm](../../tcl/bigip-bq-check-041-tmm.md) · [check-041-cli](../../tcl/bigip-bq-check-041-cli.md) · [check-041-iapp](../../tcl/bigip-bq-check-041-iapp.md) · [check-041-icall](../../tcl/bigip-bq-check-041-icall.md) · [check-041-tclsh84](../../tcl/bigip-bq-check-041-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `call` (F5 `0\|1 {invalid command name "::bnq41::bnq41p"} 0 ::`, control `0\|0 ::bnq41 1 {invalid command name "::bnq41p"}`), `qualin` (F5 `1\|can't create procedure "bnq41sub::bnq41q": unknown namespace`, control `0\|::bnq41::bnq41sub::bnq41q {} {}`), `where` (F5 `0\|{} ::bnq41p`, control `0\|::bnq41::bnq41p {}`) | [check-041-tmm](../../tcl/bigip-bq-check-041-tmm.md) · [check-041-cli](../../tcl/bigip-bq-check-041-cli.md) · [check-041-iapp](../../tcl/bigip-bq-check-041-iapp.md) · [check-041-icall](../../tcl/bigip-bq-check-041-icall.md) · [check-041-tclsh84](../../tcl/bigip-bq-check-041-tclsh84.md) |

All evidence files for this question:

- [check-041-cli](../../tcl/bigip-bq-check-041-cli.md)
- [check-041-iapp](../../tcl/bigip-bq-check-041-iapp.md)
- [check-041-icall](../../tcl/bigip-bq-check-041-icall.md)
- [check-041-tclsh84](../../tcl/bigip-bq-check-041-tclsh84.md)
- [check-041-tmm](../../tcl/bigip-bq-check-041-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-041:

````markdown
#### BIGIP-NAME-041 — `proc` with a relative name inside `namespace eval`

- **Question.** Is a relative `proc` name created in the namespace the `namespace eval` entered?
- **Why the toolchain needs it.** This is the definition-site rule every consumer uses to qualify a proc (`NativeNameProtocol::command_publication_input`). It is already known to differ in the tmsh-hosted contexts, which `BigIpExecutionContext` does not yet express.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: TMM (RULE_INIT, proc, HTTP_REQUEST) creates `::ns::p` as Tcl 8.4 does. iApp implementation, iCall and tmsh cli script create `::p` in the global namespace instead, and `::ns::p` does not exist (`namespace-definition-owner`: `evidence/tcl/bigip-log-nh20261012nsowner1-*.md`, `evidence/tcl/bigip-nh20261012nsowner1-tmsh-cli-script-0.md`). Rerun to confirm on other builds and to record the qualified-relative and absolute forms.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-041
    set bnc_obs {
        def    {namespace eval ::bnq41 {proc bnq41p {} {return [namespace current]}}; list}
        where  {list [namespace which -command ::bnq41::bnq41p] [namespace which -command ::bnq41p]}
        call   {list [catch {::bnq41::bnq41p} a] $a [catch {::bnq41p} b] $b}
        qualin {namespace eval ::bnq41 {namespace eval bnq41sub {}; proc bnq41sub::bnq41q {} {return Q}}; list [namespace which -command ::bnq41::bnq41sub::bnq41q] [namespace which -command ::bnq41sub::bnq41q] [namespace which -command ::bnq41q]}
        absin  {namespace eval ::bnq41 {proc ::bnq41r {} {return [namespace current]}}; ::bnq41r}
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
| `where` | `0` `::bnq41::bnq41p {}` | T84 (`computed-qualified`, `finite-factory` on tclsh 8.4.13) | same |
| `call` | `0` `0 ::bnq41 1 {invalid command name "::bnq41p"}` | S | same |
| `qualin` | `0` `::bnq41::bnq41sub::bnq41q {} {}` | S | same |
| `absin` | `0` `::` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: cli script: call, qualin, where; iApp: call, qualin, where; iCall: call, qualin, where. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Explained: scriptd's `proc` is a Tcl wrapper calling `_proc` from its own frame, so relative names resolve from `::` ([f5-tcl-quirk-origins](f5-tcl-quirk-origins.md)). TMM matches stock.

## Still open

Nothing for 21.x.
