# BIGIP-NAME-036: Does `$ns::arr(k)` read an element of a namespace array, and does `$ns::(k)` read the array whose simple name is empty?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-036
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `variable_reference_root_bytes` (`rust/tcl-syntax/src/naming.rs`) and `scan_var_ref`: the name part includes the `::` runs, the index starts at `(`.

## What is needed

Does `$ns::arr(k)` read an element of a namespace array, and does `$ns::(k)` read the array whose simple name is empty?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-036-tmm](../../tcl/bigip-bq-check-036-tmm.md) · [check-036-cli](../../tcl/bigip-bq-check-036-cli.md) · [check-036-iapp](../../tcl/bigip-bq-check-036-iapp.md) · [check-036-icall](../../tcl/bigip-bq-check-036-icall.md) · [check-036-tclsh84](../../tcl/bigip-bq-check-036-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-036-tmm](../../tcl/bigip-bq-check-036-tmm.md) · [check-036-cli](../../tcl/bigip-bq-check-036-cli.md) · [check-036-iapp](../../tcl/bigip-bq-check-036-iapp.md) · [check-036-icall](../../tcl/bigip-bq-check-036-icall.md) · [check-036-tclsh84](../../tcl/bigip-bq-check-036-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-036-tmm](../../tcl/bigip-bq-check-036-tmm.md) · [check-036-cli](../../tcl/bigip-bq-check-036-cli.md) · [check-036-iapp](../../tcl/bigip-bq-check-036-iapp.md) · [check-036-icall](../../tcl/bigip-bq-check-036-icall.md) · [check-036-tclsh84](../../tcl/bigip-bq-check-036-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-036-tmm](../../tcl/bigip-bq-check-036-tmm.md) · [check-036-cli](../../tcl/bigip-bq-check-036-cli.md) · [check-036-iapp](../../tcl/bigip-bq-check-036-iapp.md) · [check-036-icall](../../tcl/bigip-bq-check-036-icall.md) · [check-036-tclsh84](../../tcl/bigip-bq-check-036-tclsh84.md) |

All evidence files for this question:

- [check-036-cli](../../tcl/bigip-bq-check-036-cli.md)
- [check-036-iapp](../../tcl/bigip-bq-check-036-iapp.md)
- [check-036-icall](../../tcl/bigip-bq-check-036-icall.md)
- [check-036-tclsh84](../../tcl/bigip-bq-check-036-tclsh84.md)
- [check-036-tmm](../../tcl/bigip-bq-check-036-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-036:

````markdown
#### BIGIP-NAME-036 — Qualified names followed by `(`

- **Question.** Does `$ns::arr(k)` read an element of a namespace array, and does `$ns::(k)` read the array whose simple name is empty?
- **Why the toolchain needs it.** Selects `variable_reference_root_bytes` (`rust/tcl-syntax/src/naming.rs`) and `scan_var_ref`: the name part includes the `::` runs, the index starts at `(`.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Not measured on BIG-IP.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-036
    set bnc_obs {
        def    {namespace eval ::bnq36 {variable arr; set arr(k) NSARR; variable {}; set (e) EMPTYNAME}; set bnq36i k; list}
        qual   {set r $::bnq36::arr(k)}
        rel    {set r $bnq36::arr(k)}
        idx    {set r $::bnq36::arr($bnq36i)}
        braced {set r ${::bnq36::arr(k)}}
        etail  {set r $::bnq36::(e)}
        clean  {catch {unset {}}; list}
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
| `qual` | `0` `NSARR` | S | same |
| `rel` | `0` `NSARR` | S | same |
| `idx` | `0` `NSARR` | S | same |
| `braced` | `0` `NSARR` | S | same |
| `etail` | `0` `EMPTYNAME` | to be confirmed with tclsh8.4 | same |
| `clean` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
