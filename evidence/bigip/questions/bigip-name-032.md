# BIGIP-NAME-032: Are the empty name, names containing `$` or braces, and names or indices containing a NUL byte distinct variables?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-032
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`NativeNameProtocol::variable_root_input` selects the C-string extent (cut at NUL) for `C(V8_4)`, while `ObservedBigIpNamePolicy::variable_input` (`rust/tcl-syntax/src/naming/execution_policy.rs`) keeps the full counted key for the one measured scope. This check decides which holds elsewhere.

## What is needed

Are the empty name, names containing `$` or braces, and names or indices containing a NUL byte distinct variables?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-032-tmm](../../tcl/bigip-bq-check-032-tmm.md) · [check-032-cli](../../tcl/bigip-bq-check-032-cli.md) · [check-032-iapp](../../tcl/bigip-bq-check-032-iapp.md) · [check-032-icall](../../tcl/bigip-bq-check-032-icall.md) · [check-032-tclsh84](../../tcl/bigip-bq-check-032-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-032-tmm](../../tcl/bigip-bq-check-032-tmm.md) · [check-032-cli](../../tcl/bigip-bq-check-032-cli.md) · [check-032-iapp](../../tcl/bigip-bq-check-032-iapp.md) · [check-032-icall](../../tcl/bigip-bq-check-032-icall.md) · [check-032-tclsh84](../../tcl/bigip-bq-check-032-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-032-tmm](../../tcl/bigip-bq-check-032-tmm.md) · [check-032-cli](../../tcl/bigip-bq-check-032-cli.md) · [check-032-iapp](../../tcl/bigip-bq-check-032-iapp.md) · [check-032-icall](../../tcl/bigip-bq-check-032-icall.md) · [check-032-tclsh84](../../tcl/bigip-bq-check-032-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-032-tmm](../../tcl/bigip-bq-check-032-tmm.md) · [check-032-cli](../../tcl/bigip-bq-check-032-cli.md) · [check-032-iapp](../../tcl/bigip-bq-check-032-iapp.md) · [check-032-icall](../../tcl/bigip-bq-check-032-icall.md) · [check-032-tclsh84](../../tcl/bigip-bq-check-032-tclsh84.md) |

All evidence files for this question:

- [check-032-cli](../../tcl/bigip-bq-check-032-cli.md)
- [check-032-iapp](../../tcl/bigip-bq-check-032-iapp.md)
- [check-032-icall](../../tcl/bigip-bq-check-032-icall.md)
- [check-032-tclsh84](../../tcl/bigip-bq-check-032-tclsh84.md)
- [check-032-tmm](../../tcl/bigip-bq-check-032-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-032:

````markdown
#### BIGIP-NAME-032 — Variable names with unusual bytes

- **Question.** Are the empty name, names containing `$` or braces, and names or indices containing a NUL byte distinct variables?
- **Why the toolchain needs it.** `NativeNameProtocol::variable_root_input` selects the C-string extent (cut at NUL) for `C(V8_4)`, while `ObservedBigIpNamePolicy::variable_input` (`rust/tcl-syntax/src/naming/execution_policy.rs`) keeps the full counted key for the one measured scope. This check decides which holds elsewhere.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** Build 0.0.26 TMM HTTP_REQUEST and, for the portable variants, tmsh/iApp/iCall: NUL-bearing scalar, array-root and index names are distinct from their short forms (`evidence/tcl/bigip-r2286m-nul-*.md`, `bigip-r2286p-nul-*.md`, `bigip-r2286t-*.md`). 21.1.0.1 all seven contexts: `{}`, `{$n}`, `{{a}}` are ordinary names (`literal-variable-name-data`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-032
    set bnc_obs {
        empty  {set {} E; set r [set {}]; unset {}; set r}
        dollar {set {$bnq32} D; set r [set {$bnq32}]; unset {$bnq32}; set r}
        brace  {set {bnq32{a}} B; set {bnq32{a}}}
        nul    {set n bnq32[binary format H* 00]x; set $n NUL; set ::bnq32 PLAIN; set r [list [string length $n] [set $n] [set ::bnq32] [info exists $n]]; unset $n; set r}
        nulidx {set k a[binary format H* 00]b; set bnq32arr($k) NULIDX; set bnq32arr(a) SHORT; list [string length $k] [set bnq32arr($k)] [set bnq32arr(a)] [array size bnq32arr]}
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
| `empty` | `0` `E` | S | same |
| `dollar` | `0` `D` | S | same |
| `brace` | `0` `B` | S | same |
| `nul` | `0`, to be recorded: `7 NUL PLAIN 1` if names are counted, `7 PLAIN PLAIN 1` if cut at the NUL | to be confirmed with tclsh8.4 (BIG-IP evidence so far: counted) | to be recorded |
| `nulidx` | `0`, to be recorded: `3 NULIDX SHORT 2` if counted, `3 SHORT SHORT 1` if cut | to be confirmed with tclsh8.4 (BIG-IP evidence so far: counted) | to be recorded |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
