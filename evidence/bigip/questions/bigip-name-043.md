# BIGIP-NAME-043: Is a relative `proc` name defined while a proc body runs created in that proc's namespace, and does redefinition replace the command?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-043
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Same publication rule as BIGIP-NAME-041, reached from a call frame instead of `namespace eval`.

## What is needed

Is a relative `proc` name defined while a proc body runs created in that proc's namespace, and does redefinition replace the command?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-043-tmm](../../tcl/bigip-bq-check-043-tmm.md) · [check-043-cli](../../tcl/bigip-bq-check-043-cli.md) · [check-043-iapp](../../tcl/bigip-bq-check-043-iapp.md) · [check-043-icall](../../tcl/bigip-bq-check-043-icall.md) · [check-043-tclsh84](../../tcl/bigip-bq-check-043-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Differs from the tclsh 8.4.13 control in `innerrel` (F5 `0\|:: {} ::bnq43d`, control `0\|::bnq43 ::bnq43::bnq43d {}`) | [check-043-tmm](../../tcl/bigip-bq-check-043-tmm.md) · [check-043-cli](../../tcl/bigip-bq-check-043-cli.md) · [check-043-iapp](../../tcl/bigip-bq-check-043-iapp.md) · [check-043-icall](../../tcl/bigip-bq-check-043-icall.md) · [check-043-tclsh84](../../tcl/bigip-bq-check-043-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Differs from the tclsh 8.4.13 control in `innerrel` (F5 `0\|:: {} ::bnq43d`, control `0\|::bnq43 ::bnq43::bnq43d {}`) | [check-043-tmm](../../tcl/bigip-bq-check-043-tmm.md) · [check-043-cli](../../tcl/bigip-bq-check-043-cli.md) · [check-043-iapp](../../tcl/bigip-bq-check-043-iapp.md) · [check-043-icall](../../tcl/bigip-bq-check-043-icall.md) · [check-043-tclsh84](../../tcl/bigip-bq-check-043-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Differs from the tclsh 8.4.13 control in `innerrel` (F5 `0\|:: {} ::bnq43d`, control `0\|::bnq43 ::bnq43::bnq43d {}`) | [check-043-tmm](../../tcl/bigip-bq-check-043-tmm.md) · [check-043-cli](../../tcl/bigip-bq-check-043-cli.md) · [check-043-iapp](../../tcl/bigip-bq-check-043-iapp.md) · [check-043-icall](../../tcl/bigip-bq-check-043-icall.md) · [check-043-tclsh84](../../tcl/bigip-bq-check-043-tclsh84.md) |

All evidence files for this question:

- [check-043-cli](../../tcl/bigip-bq-check-043-cli.md)
- [check-043-iapp](../../tcl/bigip-bq-check-043-iapp.md)
- [check-043-icall](../../tcl/bigip-bq-check-043-icall.md)
- [check-043-tclsh84](../../tcl/bigip-bq-check-043-tclsh84.md)
- [check-043-tmm](../../tcl/bigip-bq-check-043-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-043:

````markdown
#### BIGIP-NAME-043 — `proc` defined inside a proc; redefinition

- **Question.** Is a relative `proc` name defined while a proc body runs created in that proc's namespace, and does redefinition replace the command?
- **Why the toolchain needs it.** Same publication rule as BIGIP-NAME-041, reached from a call frame instead of `namespace eval`.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM, tmsh, iApp: a proc defined inside a proc is callable and redefinition wins (`scripts/dev/bigip-probes/results/11-proc-semantics.txt`). The namespace it lands in is not recorded.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-043
    set bnc_obs {
        inner    {proc ::bnq43o {} {proc ::bnq43i {} {return IN}; ::bnq43i}; ::bnq43o}
        innerrel {namespace eval ::bnq43 {}; proc ::bnq43::o {} {proc bnq43d {} {return [namespace current]}; bnq43d}; list [::bnq43::o] [namespace which -command ::bnq43::bnq43d] [namespace which -command ::bnq43d]}
        redef    {proc ::bnq43r {} {return one}; proc ::bnq43r {} {return two}; ::bnq43r}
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
| `inner` | `0` `IN` | S | same |
| `innerrel` | `0` `::bnq43 ::bnq43::bnq43d {}` | S | same |
| `redef` | `0` `two` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: cli script: innerrel; iApp: innerrel; iCall: innerrel. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Explained by the same scriptd `proc` wrapper ([f5-tcl-quirk-origins](f5-tcl-quirk-origins.md)).

## Still open

Nothing for 21.x.
