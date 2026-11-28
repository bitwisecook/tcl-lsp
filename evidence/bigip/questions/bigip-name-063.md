# BIGIP-NAME-063: Are the script arguments ordinary namespace variables `::tmsh::argc` / `::tmsh::argv`, and which variables exist in `::tmsh` and `::script`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-063
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The analyser resolves `$tmsh::argv` as a qualified variable; it needs to know the namespace exists and the variables are real (`NativeNameProtocol::variable_root_input` qualified branch).

## What is needed

Are the script arguments ordinary namespace variables `::tmsh::argc` / `::tmsh::argv`, and which variables exist in `::tmsh` and `::script`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `argv` 0\|1 1 0 {/Common/bnc_c63 one {two words}}; `vars` 0\|::tmsh::argc ::tmsh::argv ::tmsh::csh; `svars` 0\|; `which` 0\|::tmsh::argv ::tmsh::argv | [check-063-cli](../../tcl/bigip-bq-check-063-cli.md) |

All evidence files for this question:

- [check-063-cli](../../tcl/bigip-bq-check-063-cli.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-063:

````markdown
#### BIGIP-NAME-063 — cli script argument variables `tmsh::argc` and `tmsh::argv`

- **Question.** Are the script arguments ordinary namespace variables `::tmsh::argc` / `::tmsh::argv`, and which variables exist in `::tmsh` and `::script`?
- **Why the toolchain needs it.** The analyser resolves `$tmsh::argv` as a qualified variable; it needs to know the namespace exists and the variables are real (`NativeNameProtocol::variable_root_input` qualified branch).
- **Environments.** tmsh cli script, run as `tmsh run cli script /Common/bnc_c63 one "two words"`.
- **Already on record.** Not measured.

```tcl
cli script /Common/bnc_c63 {
proc script::run {} {
    set bnc_id BIGIP-NAME-063
    set bnc_obs {
        argv  {list [info exists tmsh::argc] [info exists ::tmsh::argv] [catch {set tmsh::argv} m] $m}
        vars  {lsort [info vars ::tmsh::*]}
        svars {lsort [info vars ::script::*]}
        which {list [namespace which -variable tmsh::argv] [namespace which -variable ::tmsh::argv]}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

**Expected.** No Tcl 8.4 equivalent. If they are ordinary namespace variables: `argv` `0|1 1 0 {<script name> one {two words}}` (whether the script name is element 0 is to be recorded); `which` `0|::tmsh::argv ::tmsh::argv`.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
