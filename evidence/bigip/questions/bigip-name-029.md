# BIGIP-NAME-029: Do `upvar 1`, the default level, `#0`, `0`, a qualified source and an array-element source link the expected variable, and may the local name look like an array element?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-029
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `variable_alias_local_input`; the vector row `upvar(#0 aaaaa foo(bar))` is `8.4=0 …;8.5+=1 {bad variable name …}`, so F5 is assumed to allow the 8.4 form.

## What is needed

Do `upvar 1`, the default level, `#0`, `0`, a qualified source and an array-element source link the expected variable, and may the local name look like an array element?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-029-tmm](../../tcl/bigip-bq-check-029-tmm.md) · [check-029-cli](../../tcl/bigip-bq-check-029-cli.md) · [check-029-iapp](../../tcl/bigip-bq-check-029-iapp.md) · [check-029-icall](../../tcl/bigip-bq-check-029-icall.md) · [check-029-tclsh84](../../tcl/bigip-bq-check-029-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-029-tmm](../../tcl/bigip-bq-check-029-tmm.md) · [check-029-cli](../../tcl/bigip-bq-check-029-cli.md) · [check-029-iapp](../../tcl/bigip-bq-check-029-iapp.md) · [check-029-icall](../../tcl/bigip-bq-check-029-icall.md) · [check-029-tclsh84](../../tcl/bigip-bq-check-029-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-029-tmm](../../tcl/bigip-bq-check-029-tmm.md) · [check-029-cli](../../tcl/bigip-bq-check-029-cli.md) · [check-029-iapp](../../tcl/bigip-bq-check-029-iapp.md) · [check-029-icall](../../tcl/bigip-bq-check-029-icall.md) · [check-029-tclsh84](../../tcl/bigip-bq-check-029-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-029-tmm](../../tcl/bigip-bq-check-029-tmm.md) · [check-029-cli](../../tcl/bigip-bq-check-029-cli.md) · [check-029-iapp](../../tcl/bigip-bq-check-029-iapp.md) · [check-029-icall](../../tcl/bigip-bq-check-029-icall.md) · [check-029-tclsh84](../../tcl/bigip-bq-check-029-tclsh84.md) |

All evidence files for this question:

- [check-029-cli](../../tcl/bigip-bq-check-029-cli.md)
- [check-029-iapp](../../tcl/bigip-bq-check-029-iapp.md)
- [check-029-icall](../../tcl/bigip-bq-check-029-icall.md)
- [check-029-tclsh84](../../tcl/bigip-bq-check-029-tclsh84.md)
- [check-029-tmm](../../tcl/bigip-bq-check-029-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-029:

````markdown
#### BIGIP-NAME-029 — `upvar` name and level forms

- **Question.** Do `upvar 1`, the default level, `#0`, `0`, a qualified source and an array-element source link the expected variable, and may the local name look like an array element?
- **Why the toolchain needs it.** Selects `variable_alias_local_input`; the vector row `upvar(#0 aaaaa foo(bar))` is `8.4=0 …;8.5+=1 {bad variable name …}`, so F5 is assumed to allow the 8.4 form.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST: `upvar 1`, `upvar #0`, `upvar 0`, unset through a link (`evidence/tcl/bigip-r2286c-dynamic-upvar*.md`). The array-looking local name is not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-029
    set bnc_obs {
        lvl1   {proc ::bnq29set {n} {upvar 1 $n v; set v SET}; proc ::bnq29c {} {set x 0; ::bnq29set x; return $x}; ::bnq29c}
        deflt  {proc ::bnq29set2 {n} {upvar $n v; set v DEF}; proc ::bnq29c2 {} {set x 0; ::bnq29set2 x; return $x}; ::bnq29c2}
        abs0   {set ::bnq29g 0; proc ::bnq29a {} {upvar #0 bnq29g v; set v ABS}; ::bnq29a; set ::bnq29g}
        zero   {proc ::bnq29z {} {set x 0; upvar 0 x y; set y ZERO; return $x}; ::bnq29z}
        qual   {namespace eval ::bnq29 {variable q 0}; proc ::bnq29q {} {upvar ::bnq29::q v; set v QUAL}; ::bnq29q; set ::bnq29::q}
        elem   {proc ::bnq29e {} {set a(k) 0; upvar 0 a(k) e; set e ELEM; return $a(k)}; ::bnq29e}
        arrloc {set i [interp create]; set c [catch {interp eval $i {set g 1; upvar #0 g l(bar); set g}} m]; interp delete $i; list $c $m}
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
| `lvl1` | `0` `SET` | S | same |
| `deflt` | `0` `DEF` | S | same |
| `abs0` | `0` `ABS` | V-var | same |
| `zero` | `0` `ZERO` | S | same |
| `qual` | `0` `QUAL` | V-var | same |
| `elem` | `0` `ELEM` | V-var | same |
| `arrloc` | `0` `0 1` | V-var | 8.5+: `1 {bad variable name "l(bar)": can't create a scalar variable that looks like an array element}` |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
