# BIGIP-NAME-031: Where does a combined `name(index)` operand split, and which bytes may the index contain?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-031
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `NativeNameProtocol::combined_variable_input` (`rust/tcl-syntax/src/naming/native.rs`) and `split_array_name` / `split_element_ref` (`rust/tcl-syntax/src/naming.rs`): first `(` to final `)`.

## What is needed

Where does a combined `name(index)` operand split, and which bytes may the index contain?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-031-tmm](../../tcl/bigip-bq-check-031-tmm.md) · [check-031-cli](../../tcl/bigip-bq-check-031-cli.md) · [check-031-iapp](../../tcl/bigip-bq-check-031-iapp.md) · [check-031-icall](../../tcl/bigip-bq-check-031-icall.md) · [check-031-tclsh84](../../tcl/bigip-bq-check-031-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-031-tmm](../../tcl/bigip-bq-check-031-tmm.md) · [check-031-cli](../../tcl/bigip-bq-check-031-cli.md) · [check-031-iapp](../../tcl/bigip-bq-check-031-iapp.md) · [check-031-icall](../../tcl/bigip-bq-check-031-icall.md) · [check-031-tclsh84](../../tcl/bigip-bq-check-031-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-031-tmm](../../tcl/bigip-bq-check-031-tmm.md) · [check-031-cli](../../tcl/bigip-bq-check-031-cli.md) · [check-031-iapp](../../tcl/bigip-bq-check-031-iapp.md) · [check-031-icall](../../tcl/bigip-bq-check-031-icall.md) · [check-031-tclsh84](../../tcl/bigip-bq-check-031-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-031-tmm](../../tcl/bigip-bq-check-031-tmm.md) · [check-031-cli](../../tcl/bigip-bq-check-031-cli.md) · [check-031-iapp](../../tcl/bigip-bq-check-031-iapp.md) · [check-031-icall](../../tcl/bigip-bq-check-031-icall.md) · [check-031-tclsh84](../../tcl/bigip-bq-check-031-tclsh84.md) |

All evidence files for this question:

- [check-031-cli](../../tcl/bigip-bq-check-031-cli.md)
- [check-031-iapp](../../tcl/bigip-bq-check-031-iapp.md)
- [check-031-icall](../../tcl/bigip-bq-check-031-icall.md)
- [check-031-tclsh84](../../tcl/bigip-bq-check-031-tclsh84.md)
- [check-031-tmm](../../tcl/bigip-bq-check-031-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-031:

````markdown
#### BIGIP-NAME-031 — Array element names given to commands (`set name(index)`)

- **Question.** Where does a combined `name(index)` operand split, and which bytes may the index contain?
- **Why the toolchain needs it.** Selects `NativeNameProtocol::combined_variable_input` (`rust/tcl-syntax/src/naming/native.rs`) and `split_array_name` / `split_element_ref` (`rust/tcl-syntax/src/naming.rs`): first `(` to final `)`.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: `arr(a::b(c))` has index `a::b(c)` (`array-index-colons-parentheses`). Build 0.0.26 TMM HTTP_REQUEST: `()`, `(k)`, `A()`, `A(k(l))`, `A(k)tail` all accepted (`evidence/tcl/bigip-r2286t-counted-input-boundaries.md`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-031
    set bnc_obs {
        basic   {set bnq31a(k) 1; list [array exists bnq31a] [array names bnq31a]}
        nested  {set {bnq31a(x(y))} 2; lsort [array names bnq31a]}
        space   {set {bnq31a(a b)} 3; set {bnq31a(a b)}}
        empty   {set bnq31a() 4; set bnq31a()}
        colons  {set {bnq31a(p::q)} 5; set {bnq31a(p::q)}}
        nsarr   {namespace eval ::bnq31 {}; set ::bnq31::arr(k) 6; list [array exists ::bnq31::arr] [set ::bnq31::arr(k)]}
        tail    {set {bnq31b(k)x} 7; list [array exists bnq31b] [info exists {bnq31b(k)x}]}
        scalarr {set bnq31s 1; set bnq31s(k) 2}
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
| `basic` | `0` `1 k` | S | same |
| `nested` | `0` `k x(y)` | S | same |
| `space` | `0` `3` | S | same |
| `empty` | `0` `4` | S | same |
| `colons` | `0` `5` | S | same |
| `nsarr` | `0` `1 6` | S | same |
| `tail` | `0` `0 1` | S | same |
| `scalarr` | `1` `can't set "bnq31s(k)": variable isn't array` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
