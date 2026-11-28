# BIGIP-NAME-050: Does the `RULE_INIT` body run at the global level, and is a bare variable set there a global variable?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-050
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Decides whether names in `RULE_INIT` are frame-local or global for the analyser (`source_variable_name_is_frame_local`, `rust/tcl-syntax/src/naming.rs`) and whether `MeasuredBigIpNameScope` needs a `RULE_INIT` member.

## What is needed

Does the `RULE_INIT` body run at the global level, and is a bare variable set there a global variable?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `global` (F5 `0\|1 1 0`, control `0\|0 0 0`), `local` (F5 `0\|1 {} bnq50bare bnq50bare`, control `0\|0 {} {} {}`) | [check-050-tmm](../../tcl/bigip-bq-check-050-tmm.md) · [check-050-tclsh84](../../tcl/bigip-bq-check-050-tclsh84.md) |

All evidence files for this question:

- [check-050-tclsh84](../../tcl/bigip-bq-check-050-tclsh84.md)
- [check-050-tmm](../../tcl/bigip-bq-check-050-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-050:

````markdown
#### BIGIP-NAME-050 — Bare variables in `RULE_INIT`

- **Question.** Does the `RULE_INIT` body run at the global level, and is a bare variable set there a global variable?
- **Why the toolchain needs it.** Decides whether names in `RULE_INIT` are frame-local or global for the analyser (`source_variable_name_is_frame_local`, `rust/tcl-syntax/src/naming.rs`) and whether `MeasuredBigIpNameScope` needs a `RULE_INIT` member.
- **Environments.** TMM `RULE_INIT`.
- **Already on record.** 21.1.0.1: `namespace current` is `::` in `RULE_INIT` (`evidence/tcl/bigip-r2286l-s-namespace.md`). Frame level and global visibility not recorded as a result.

```tcl
when RULE_INIT {
    set bnq50bare BARE
    set bnc_id BIGIP-NAME-050
    set bnc_obs {
        frame  {list [info level] [namespace current]}
        local  {list [info exists bnq50bare] [info locals bnq50*] [info vars bnq50*] [info globals bnq50*]}
        global {uplevel #0 {list [info exists bnq50bare] [info exists ::bnq50bare] [info level]}}
        upl    {uplevel #0 {set bnq50g G}; list [info exists bnq50g] [info exists ::bnq50g]}
        clean  {catch {unset bnq50bare}; catch {unset ::bnq50g}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `frame` | `0` `0 ::` | S (script evaluated at the global level) | same |
| `local` | `0` `1 {} bnq50bare bnq50bare` | S, same condition | same |
| `global` | `0` `1 1 0` | S, same condition | same |
| `upl` | `0` `1 1` | S, same condition | same |
| `clean` | `0`, empty | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: global, local. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Bare variables set in `RULE_INIT` are globals: `RULE_INIT` runs at level 0.

## Still open

Nothing for 21.x.
