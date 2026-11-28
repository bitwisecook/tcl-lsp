# BIGIP-NAME-048: Is `static::x` a variable in a real namespace `::static`: does `namespace exists ::static` hold, do `::static::x` and `static::x` name the same cell, and is it visible to `info vars` and `namespace which`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-048
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The simulator stores `static::` cells through namespace machinery (`AuthoredTmmStaticPolicy` in `rust/tcl-runtime-api/src/authored_tmm.rs`, `rust/tcl-vm/src/interp/authored_tmm_static.rs`), and `ObservedBigIpNamePolicy` refuses every qualified name including `static::x`. Whether TMM treats `static` as an ordinary namespace is not measured.

## What is needed

Is `static::x` a variable in a real namespace `::static`: does `namespace exists ::static` hold, do `::static::x` and `static::x` name the same cell, and is it visible to `info vars` and `namespace which`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `clean` (F5 `0\|0`, control `1\|can't unset "static::bnq48": no such variable`), `exist` (F5 `0\|1 1 1`, control `0\|0 0 0`), `link` (F5 `0\|INIT`, control `1\|can't access "static::bnq48": parent namespace doesn't exist`), `nsex` (F5 `0\|1 1 1`, control `0\|0 0 0`), `other` (F5 `0\|1 0 INIT`, control `0\|0 1 {can't read "static::bnq48": no such variable}`), `read` (F5 `0\|0 INIT`, control `0\|1 {can't read "::static::bnq48": no such variable}`) | [check-048-tmm](../../tcl/bigip-bq-check-048-tmm.md) · [check-048-tclsh84](../../tcl/bigip-bq-check-048-tclsh84.md) |

All evidence files for this question:

- [check-048-tclsh84](../../tcl/bigip-bq-check-048-tclsh84.md)
- [check-048-tmm](../../tcl/bigip-bq-check-048-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-048:

````markdown
#### BIGIP-NAME-048 — Is `static` a Tcl namespace?

- **Question.** Is `static::x` a variable in a real namespace `::static`: does `namespace exists ::static` hold, do `::static::x` and `static::x` name the same cell, and is it visible to `info vars` and `namespace which`?
- **Why the toolchain needs it.** The simulator stores `static::` cells through namespace machinery (`AuthoredTmmStaticPolicy` in `rust/tcl-runtime-api/src/authored_tmm.rs`, `rust/tcl-vm/src/interp/authored_tmm_static.rs`), and `ObservedBigIpNamePolicy` refuses every qualified name including `static::x`. Whether TMM treats `static` as an ordinary namespace is not measured.
- **Environments.** TMM `RULE_INIT`.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST: `set static::x` works from evaluated text; `global static::x` gives a local `x`; a variable trace reports the name as written (`static::…`) (`evidence/tcl/bigip-r2286c-dynamic-static-global-link.md`, `…-trace-static.md`). `namespace exists ::static`, the `::static::` spelling and `info vars` are not measured.

```tcl
when RULE_INIT {
    set static::bnq48 INIT
    set bnc_id BIGIP-NAME-048
    set bnc_obs {
        nsex  {list [namespace exists ::static] [namespace exists static] [expr {[lsearch -exact [namespace children ::] ::static] >= 0}]}
        exist {list [info exists static::bnq48] [info exists ::static::bnq48] [info exists :::static::bnq48]}
        read  {list [catch {set ::static::bnq48} a] $a}
        vars  {list [info vars ::static::bnq48*] [info vars static::bnq48*] [namespace which -variable static::bnq48]}
        write {set ::static::bnq48w ABS; list [info exists static::bnq48w] [set static::bnq48w]}
        link  {proc ::bnq48p {} {global static::bnq48; return $bnq48}; ::bnq48p}
        other {namespace eval ::bnq48ns {list [info exists static::bnq48] [catch {set static::bnq48} m] $m}}
        clean {unset static::bnq48; catch {unset static::bnq48w}; info exists static::bnq48}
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
| `nsex` | `0` `1 1 1` | S if `::static` is an ordinary namespace | same |
| `exist` | `0` `1 1 1` | S, same condition | same |
| `read` | `0` `0 INIT` | S, same condition | same |
| `vars` | `0` `::static::bnq48 ::static::bnq48 ::static::bnq48` | to be confirmed with tclsh8.4, same condition | same |
| `write` | `0` `1 ABS` | S, same condition | same |
| `link` | `0` `INIT` | S (measured on build 0.0.26) | same |
| `other` | `0` `1 0 INIT` | S (relative-qualified names fall back to `::`) | 9.0: variables have no global fallback |
| `clean` | `0` `0` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: clean, exist, link, nsex, other, read, vars, write. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. In TMM `static` is a real namespace (`namespace exists static` is true) and `static::` variables are ordinary namespace variables.

## Still open

Nothing for 21.x.
