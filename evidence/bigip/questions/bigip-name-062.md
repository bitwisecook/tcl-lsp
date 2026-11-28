# BIGIP-NAME-062: In which namespace are a cli script's top-level `proc name`, `proc script::name` and a proc defined at run time inside `script::run` created?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-062
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry models `script::run`, `script::init`, `script::help`, `script::tabc` as entry points (`rust/tcl-registry/src/commands/iapps/script__run.rs`); helper procs must be qualified the way tmsh creates them. The measured relative-`proc` behaviour (BIGIP-NAME-041) makes the 8.4 reading doubtful here.

## What is needed

In which namespace are a cli script's top-level `proc name`, `proc script::name` and a proc defined at run time inside `script::run` created?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `helper` 0\|::bnq62h ::bnq62h {}; `scoped` 0\|::script::bnq62s ::script::bnq62s {}; `call` 0\|0 :: 0 ::script; `procs` 0\|::script::bnq62s ::script::run; `inrun` 0\|{} ::bnq62d 0 ::; `clean` 0\| | [check-062-cli](../../tcl/bigip-bq-check-062-cli.md) |

All evidence files for this question:

- [check-062-cli](../../tcl/bigip-bq-check-062-cli.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-062:

````markdown
#### BIGIP-NAME-062 — Where procs defined in a cli script live

- **Question.** In which namespace are a cli script's top-level `proc name`, `proc script::name` and a proc defined at run time inside `script::run` created?
- **Why the toolchain needs it.** The registry models `script::run`, `script::init`, `script::help`, `script::tabc` as entry points (`rust/tcl-registry/src/commands/iapps/script__run.rs`); helper procs must be qualified the way tmsh creates them. The measured relative-`proc` behaviour (BIGIP-NAME-041) makes the 8.4 reading doubtful here.
- **Environments.** tmsh cli script.
- **Already on record.** 21.1.0.1: inside `script::run` (namespace `::script`), `namespace eval ::ns {proc p …}` created `::p`, not `::ns::p` and not `::script::p` (`evidence/tcl/bigip-nh20261012nsowner1-tmsh-cli-script-0.md`). Top-level helper placement not measured.

```tcl
cli script /Common/bnc_c62 {
proc bnq62h {} { return [namespace current] }
proc script::bnq62s {} { return [namespace current] }
proc script::run {} {
    set bnc_id BIGIP-NAME-062
    set bnc_obs {
        helper {list [namespace which -command bnq62h] [namespace which -command ::bnq62h] [namespace which -command ::script::bnq62h]}
        scoped {list [namespace which -command bnq62s] [namespace which -command ::script::bnq62s] [namespace which -command ::bnq62s]}
        call   {list [catch {bnq62h} a] $a [catch {bnq62s} b] $b}
        procs  {lsort [info procs ::script::*]}
        inrun  {proc bnq62d {} {namespace current}; list [namespace which -command ::script::bnq62d] [namespace which -command ::bnq62d] [catch {bnq62d} c] $c}
        clean  {foreach c {::bnq62h ::bnq62d ::script::bnq62h ::script::bnq62d ::script::bnq62s} {catch {rename $c {}}}; list}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
}
}
```

**Expected.** Under Tcl 8.4 rules, with the script text evaluated in `::` and `script::run` running in `::script`: `helper` `0|::bnq62h ::bnq62h {}`; `scoped` `0|::script::bnq62s ::script::bnq62s {}`; `call` `0|0 :: 0 ::script`; `inrun` `0|::script::bnq62d {} 0 ::script`. The measured tmsh behaviour predicts `inrun` = `{} ::bnq62d 0 ::`.

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
