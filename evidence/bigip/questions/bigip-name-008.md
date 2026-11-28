# BIGIP-NAME-008: What does `namespace which` return for relative, fallback, absolute, missing and built-in names?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-008
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Drives `original_script_name_query_support` (`rust/tcl-syntax/src/naming/script_name_query.rs`) and every consumer that turns a written name into a fully qualified one.

## What is needed

What does `namespace which` return for relative, fallback, absolute, missing and built-in names?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-008-tmm](../../tcl/bigip-bq-check-008-tmm.md) · [check-008-cli](../../tcl/bigip-bq-check-008-cli.md) · [check-008-iapp](../../tcl/bigip-bq-check-008-iapp.md) · [check-008-icall](../../tcl/bigip-bq-check-008-icall.md) · [check-008-tclsh84](../../tcl/bigip-bq-check-008-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-008-tmm](../../tcl/bigip-bq-check-008-tmm.md) · [check-008-cli](../../tcl/bigip-bq-check-008-cli.md) · [check-008-iapp](../../tcl/bigip-bq-check-008-iapp.md) · [check-008-icall](../../tcl/bigip-bq-check-008-icall.md) · [check-008-tclsh84](../../tcl/bigip-bq-check-008-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-008-tmm](../../tcl/bigip-bq-check-008-tmm.md) · [check-008-cli](../../tcl/bigip-bq-check-008-cli.md) · [check-008-iapp](../../tcl/bigip-bq-check-008-iapp.md) · [check-008-icall](../../tcl/bigip-bq-check-008-icall.md) · [check-008-tclsh84](../../tcl/bigip-bq-check-008-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-008-tmm](../../tcl/bigip-bq-check-008-tmm.md) · [check-008-cli](../../tcl/bigip-bq-check-008-cli.md) · [check-008-iapp](../../tcl/bigip-bq-check-008-iapp.md) · [check-008-icall](../../tcl/bigip-bq-check-008-icall.md) · [check-008-tclsh84](../../tcl/bigip-bq-check-008-tclsh84.md) |

All evidence files for this question:

- [check-008-cli](../../tcl/bigip-bq-check-008-cli.md)
- [check-008-iapp](../../tcl/bigip-bq-check-008-iapp.md)
- [check-008-icall](../../tcl/bigip-bq-check-008-icall.md)
- [check-008-tclsh84](../../tcl/bigip-bq-check-008-tclsh84.md)
- [check-008-tmm](../../tcl/bigip-bq-check-008-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-008:

````markdown
#### BIGIP-NAME-008 — `namespace which -command`

- **Question.** What does `namespace which` return for relative, fallback, absolute, missing and built-in names?
- **Why the toolchain needs it.** Drives `original_script_name_query_support` (`rust/tcl-syntax/src/naming/script_name_query.rs`) and every consumer that turns a written name into a fully qualified one.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1: `namespace which -command set` is `::set` in TMM, tmsh, iApp and iCall (`docs/design/analysis/name-resolution-proofs/bigip-namespace-command-currency.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-008
    set bnc_obs {
        def     {namespace eval ::bnq8 {}; proc ::bnq8::p {} {}; proc ::bnq8g {} {}; list}
        rel     {namespace eval ::bnq8 {namespace which -command p}}
        fall    {namespace eval ::bnq8 {namespace which -command bnq8g}}
        abs     {namespace which -command ::bnq8::p}
        miss    {namespace which -command ::bnq8::none}
        builtin {namespace eval ::bnq8 {namespace which -command set}}
        noflag  {namespace which bnq8g}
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
| `rel` | `0` `::bnq8::p` | V-ns | same |
| `fall` | `0` `::bnq8g` | V-ns | same |
| `abs` | `0` `::bnq8::p` | V-ns | same |
| `miss` | `0`, empty | V-ns | same |
| `builtin` | `0` `::set` | V-ns (`which foreach`) | same |
| `noflag` | `0` `::bnq8g` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
