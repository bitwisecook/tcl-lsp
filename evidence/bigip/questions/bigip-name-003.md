# BIGIP-NAME-003: When the current namespace lacks the command, is the global namespace the only fallback (no parent namespaces, no `namespace path`)?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-003
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Same resolver. 8.4 has no `namespace path`, so the candidate list is exactly current, then global (`command_resolution_vectors.txt`, rows `::a::b | - | ::a::helper | helper | -`).

## What is needed

When the current namespace lacks the command, is the global namespace the only fallback (no parent namespaces, no `namespace path`)?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Every label matches the tclsh 8.4.13 control. | [check-003-tmm](../../tcl/bigip-bq-check-003-tmm.md) · [check-003-cli](../../tcl/bigip-bq-check-003-cli.md) · [check-003-iapp](../../tcl/bigip-bq-check-003-iapp.md) · [check-003-icall](../../tcl/bigip-bq-check-003-icall.md) · [check-003-tclsh84](../../tcl/bigip-bq-check-003-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Every label matches the tclsh 8.4.13 control. | [check-003-tmm](../../tcl/bigip-bq-check-003-tmm.md) · [check-003-cli](../../tcl/bigip-bq-check-003-cli.md) · [check-003-iapp](../../tcl/bigip-bq-check-003-iapp.md) · [check-003-icall](../../tcl/bigip-bq-check-003-icall.md) · [check-003-tclsh84](../../tcl/bigip-bq-check-003-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Every label matches the tclsh 8.4.13 control. | [check-003-tmm](../../tcl/bigip-bq-check-003-tmm.md) · [check-003-cli](../../tcl/bigip-bq-check-003-cli.md) · [check-003-iapp](../../tcl/bigip-bq-check-003-iapp.md) · [check-003-icall](../../tcl/bigip-bq-check-003-icall.md) · [check-003-tclsh84](../../tcl/bigip-bq-check-003-tclsh84.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Every label matches the tclsh 8.4.13 control. | [check-003-tmm](../../tcl/bigip-bq-check-003-tmm.md) · [check-003-cli](../../tcl/bigip-bq-check-003-cli.md) · [check-003-iapp](../../tcl/bigip-bq-check-003-iapp.md) · [check-003-icall](../../tcl/bigip-bq-check-003-icall.md) · [check-003-tclsh84](../../tcl/bigip-bq-check-003-tclsh84.md) |

All evidence files for this question:

- [check-003-cli](../../tcl/bigip-bq-check-003-cli.md)
- [check-003-iapp](../../tcl/bigip-bq-check-003-iapp.md)
- [check-003-icall](../../tcl/bigip-bq-check-003-icall.md)
- [check-003-tclsh84](../../tcl/bigip-bq-check-003-tclsh84.md)
- [check-003-tmm](../../tcl/bigip-bq-check-003-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-003:

````markdown
#### BIGIP-NAME-003 — Global fallback; no walk through ancestor namespaces

- **Question.** When the current namespace lacks the command, is the global namespace the only fallback (no parent namespaces, no `namespace path`)?
- **Why the toolchain needs it.** Same resolver. 8.4 has no `namespace path`, so the candidate list is exactly current, then global (`command_resolution_vectors.txt`, rows `::a::b | - | ::a::helper | helper | -`).
- **Environments.** TMM `RULE_INIT` (complete body below); tmsh cli script, iApp implementation and iCall with the §2 wrappers and the same `bnc_id` / `bnc_obs` lines, global mode.
- **Already on record.** 21.1.0.1 TMM (RULE_INIT, proc, HTTP_REQUEST): no ancestor walk. The tmsh-hosted contexts returned the parent's proc, but that probe defined it with a relative `proc` inside `namespace eval`, which those contexts place in `::` (see BIGIP-NAME-041); this check uses absolute `proc` names to separate the two effects.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-003
    set bnc_obs {
        def    {namespace eval ::bnq3::kid {}; proc ::bnq3::bnq3anc {} {return PARENT}; proc ::bnq3glob {} {return GLOBAL}; list}
        fallbk {namespace eval ::bnq3::kid {bnq3glob}}
        ancest {namespace eval ::bnq3::kid {bnq3anc}}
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
| `fallbk` | `0` `GLOBAL` | V-cmd | same |
| `ancest` | `1` `invalid command name "bnq3anc"` | V-cmd | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Matches the tclsh 8.4.13 control in every context run.

## Still open

Nothing for 21.x.
