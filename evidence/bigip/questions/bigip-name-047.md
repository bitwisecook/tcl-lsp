# BIGIP-NAME-047: What do `namespace current`, `info level`, `namespace which` and `info procs` report inside a proc reached through `call`, and which frame does `upvar 1` reach?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-047
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

Frame and namespace of a called proc decide how `upvar`/`uplevel` names in library rules are resolved (`MeasuredBigIpNameScope` in `rust/tcl-syntax/src/naming/execution_policy.rs` covers only `HTTP_REQUEST` bodies).

## What is needed

What do `namespace current`, `info level`, `namespace which` and `info procs` report inside a proc reached through `call`, and which frame does `upvar 1` reach?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-047\|tmm0\|event\|0\|:: 3 {} {} :: 2\|CHANGED; BNC\|BIGIP-NAME-047\|tmm0\|init\|0\|:: 1 {} {} :: 0\|CHANGED | [check-047-tmm](../../tcl/bigip-bq-check-047-tmm.md) |

All evidence files for this question:

- [check-047-tmm](../../tcl/bigip-bq-check-047-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-047:

````markdown
#### BIGIP-NAME-047 — Inside a called iRule proc

- **Question.** What do `namespace current`, `info level`, `namespace which` and `info procs` report inside a proc reached through `call`, and which frame does `upvar 1` reach?
- **Why the toolchain needs it.** Frame and namespace of a called proc decide how `upvar`/`uplevel` names in library rules are resolved (`MeasuredBigIpNameScope` in `rust/tcl-syntax/src/naming/execution_policy.rs` covers only `HTTP_REQUEST` bodies).
- **Environments.** TMM `RULE_INIT` and `HTTP_REQUEST` (two rules; the caller needs a lab virtual server for the second line).
- **Already on record.** 21.1.0.1 build 0.0.26: `namespace current` is `::` in the provider proc for local and cross-rule calls; `upvar 1` changes the caller's event-local variable (`bigip-procedure-owner-route.md`). `info level` values recorded in `evidence/tcl/bigip-log-nh20261012native2-*.md` (`provider-local-upvar-write`).

The proc body keeps `namespace` out of the rule source by holding the query as data:

```tcl
ltm rule /Common/bnc_p47 {
proc bnq47in {name} {
    upvar 1 $name v
    set v CHANGED
    set q {list [namespace current] [info level] [namespace which -command bnq47in] [info procs bnq47*] [uplevel 1 {namespace current}] [uplevel 1 {info level}]}
    return [eval $q]
}
}
ltm rule /Common/bnc_r47 {
when RULE_INIT {
    set bnq47x BEFORE
    set bnc_rc [catch {call bnc_p47::bnq47in bnq47x} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    log local0. "BNC|BIGIP-NAME-047|tmm[TMM::cmp_unit]|init|$bnc_rc|$bnc_r|$bnq47x"
}
when HTTP_REQUEST {
    set bnq47y BEFORE
    set bnc_rc [catch {call bnc_p47::bnq47in bnq47y} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
    log local0. "BNC|BIGIP-NAME-047|tmm[TMM::cmp_unit]|event|$bnc_rc|$bnc_r|$bnq47y"
    HTTP::respond 200 content "BNC [TMM::cmp_unit]" Connection close
}
}
```

**Expected.** No Tcl 8.4 equivalent. An ordinary 8.4 proc called from the global level would print `:: 1 ::bnq47in bnq47in :: 0` and leave the caller variable `CHANGED`. Record both lines for every TMM.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
