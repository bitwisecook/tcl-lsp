# BIGIP-NAME-015: Does a command name with a space or assembled at run time reach the same command as its literal spelling, and does string interpolation split it?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-015
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Selects `native_command_source_word` (`rust/tcl-syntax/src/naming/native.rs`) and `word_is_dynamic` (`rust/tcl-syntax/src/naming.rs`): the name is the whole first word after substitution.

## What is needed

Does a command name with a space or assembled at run time reach the same command as its literal spelling, and does string interpolation split it?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-015-tmm](../../tcl/bigip-bq-check-015-tmm.md) · [check-015-cli](../../tcl/bigip-bq-check-015-cli.md) · [check-015-iapp](../../tcl/bigip-bq-check-015-iapp.md) · [check-015-icall](../../tcl/bigip-bq-check-015-icall.md) · [check-015-tclsh84](../../tcl/bigip-bq-check-015-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-015-tmm](../../tcl/bigip-bq-check-015-tmm.md) · [check-015-cli](../../tcl/bigip-bq-check-015-cli.md) · [check-015-iapp](../../tcl/bigip-bq-check-015-iapp.md) · [check-015-icall](../../tcl/bigip-bq-check-015-icall.md) · [check-015-tclsh84](../../tcl/bigip-bq-check-015-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-015-tmm](../../tcl/bigip-bq-check-015-tmm.md) · [check-015-cli](../../tcl/bigip-bq-check-015-cli.md) · [check-015-iapp](../../tcl/bigip-bq-check-015-iapp.md) · [check-015-icall](../../tcl/bigip-bq-check-015-icall.md) · [check-015-tclsh84](../../tcl/bigip-bq-check-015-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-015-tmm](../../tcl/bigip-bq-check-015-tmm.md) · [check-015-cli](../../tcl/bigip-bq-check-015-cli.md) · [check-015-iapp](../../tcl/bigip-bq-check-015-iapp.md) · [check-015-icall](../../tcl/bigip-bq-check-015-icall.md) · [check-015-tclsh84](../../tcl/bigip-bq-check-015-tclsh84.md) |

All evidence files for this question:

- [check-015-cli](../../tcl/bigip-bq-check-015-cli.md)
- [check-015-iapp](../../tcl/bigip-bq-check-015-iapp.md)
- [check-015-icall](../../tcl/bigip-bq-check-015-icall.md)
- [check-015-tclsh84](../../tcl/bigip-bq-check-015-tclsh84.md)
- [check-015-tmm](../../tcl/bigip-bq-check-015-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-015:

````markdown
#### BIGIP-NAME-015 — Command heads that are braced, substituted, computed or list-built

- **Question.** Does a command name with a space or assembled at run time reach the same command as its literal spelling, and does string interpolation split it?
- **Why the toolchain needs it.** Selects `native_command_source_word` (`rust/tcl-syntax/src/naming/native.rs`) and `word_is_dynamic` (`rust/tcl-syntax/src/naming.rs`): the name is the whole first word after substitution.
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1, all seven contexts: braced, quoted, substituted and list-prefix heads reach the proc; an interpolated script string splits at the space (`name-braced-head`, `name-substituted-head`, `name-list-prefix`, `name-script-prefix-near-miss`).

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-015
    set bnc_obs {
        def    {namespace eval ::bnq15 {}; proc {::bnq15::two words} {x} {return $x}; proc ::bnq15::h {} {return H}; list}
        braced {{::bnq15::two words} A}
        subst  {set h {::bnq15::two words}; $h B}
        comp   {set n ::bnq15; ${n}::h}
        strng  {set h {::bnq15::two words}; eval "$h C"}
        listp  {set p [list {::bnq15::two words} D]; eval $p}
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
| `braced` | `0` `A` | T84 (`list-prefix`) | same |
| `subst` | `0` `B` | T84 | same |
| `comp` | `0` `H` | T84 (`computed-qualified`) | same |
| `strng` | `1` `invalid command name "::bnq15::two"` | T84 (`string-prefix-near-miss`) | same |
| `listp` | `0` `D` | T84 (`list-prefix`) | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
