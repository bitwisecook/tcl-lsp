# BIGIP-NAME-061: Is `tmsh` a real Tcl namespace, are its commands visible to `namespace which` and `info commands`, and are they reachable from another namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-061
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry lists `tmsh::*` commands by qualified name (`rust/tcl-registry/src/commands/iapps/tmsh__*.rs`); the resolver must know whether they follow ordinary relative-qualified lookup.

## What is needed

Is `tmsh` a real Tcl namespace, are its commands visible to `namespace which` and `info commands`, and are they reachable from another namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli script | Ran; no stock control for this area (work order section 2.5). Lines: `nsex` 0\|1 1 0; `which` 0\|::tmsh::version ::tmsh::version ::tmsh::get_field_value; `count` 0\|94 43 0; `names` 0\|::tmsh::add_help ::tmsh::add_tabc ::tmsh::begin_transaction ::tmsh::builtin_help ::tmsh::builtin_tabc ::tmsh::cancel_transaction ::tmsh::cd ::tmsh::clear_screen; `rel` 0\|::tmsh::version; `call` 0\|21.1.0.1 | [check-061-cli](../../tcl/bigip-bq-check-061-cli.md) · [check-061-iapp](../../tcl/bigip-bq-check-061-iapp.md) · [check-061-icall](../../tcl/bigip-bq-check-061-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `nsex` 0\|1 1 1; `which` 0\|::tmsh::version ::tmsh::version ::tmsh::get_field_value; `count` 0\|95 33 0; `names` 0\|::tmsh::cd ::tmsh::cp ::tmsh::create ::tmsh::delete ::tmsh::expand_macro ::tmsh::generate ::tmsh::get_config ::tmsh::get_field_names; `rel` 0\|::tmsh::version; `call` 0\|21.1.0.1 | [check-061-cli](../../tcl/bigip-bq-check-061-cli.md) · [check-061-iapp](../../tcl/bigip-bq-check-061-iapp.md) · [check-061-icall](../../tcl/bigip-bq-check-061-icall.md) |
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iCall | Ran; no stock control for this area (work order section 2.5). Lines: `nsex` 0\|1 1 1; `which` 0\|::tmsh::version ::tmsh::version ::tmsh::get_field_value; `count` 0\|95 36 0; `names` 0\|::tmsh::begin_transaction ::tmsh::cancel_transaction ::tmsh::cd ::tmsh::commit_transaction ::tmsh::cp ::tmsh::create ::tmsh::delete ::tmsh::expand_macro; `rel` 0\|::tmsh::version; `call` 0\|21.1.0.1 | [check-061-cli](../../tcl/bigip-bq-check-061-cli.md) · [check-061-iapp](../../tcl/bigip-bq-check-061-iapp.md) · [check-061-icall](../../tcl/bigip-bq-check-061-icall.md) |

All evidence files for this question:

- [check-061-cli](../../tcl/bigip-bq-check-061-cli.md)
- [check-061-iapp](../../tcl/bigip-bq-check-061-iapp.md)
- [check-061-icall](../../tcl/bigip-bq-check-061-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-061:

````markdown
#### BIGIP-NAME-061 — The `tmsh::` command namespace

- **Question.** Is `tmsh` a real Tcl namespace, are its commands visible to `namespace which` and `info commands`, and are they reachable from another namespace?
- **Why the toolchain needs it.** The registry lists `tmsh::*` commands by qualified name (`rust/tcl-registry/src/commands/iapps/tmsh__*.rs`); the resolver must know whether they follow ordinary relative-qualified lookup.
- **Environments.** tmsh cli script (shown); iApp implementation and iCall with the §2 wrappers.
- **Already on record.** 21.1.0.1: `tmsh::version` returns `21.1.0.1` in iApp implementation and iCall and is `invalid command name` in TMM (`evidence/tcl/bigip-r2286l-p-tmsh-version.md`); 95 commands in the tmsh-hosted interpreters. Namespace existence and inventories not measured.

```tcl
cli script /Common/bnc_c61 {
proc script::run {} {
    set bnc_id BIGIP-NAME-061
    set bnc_obs {
        nsex  {list [namespace exists ::tmsh] [namespace exists ::script] [namespace exists ::iapp]}
        which {list [namespace which -command tmsh::version] [namespace which -command ::tmsh::version] [namespace which -command tmsh::get_field_value]}
        count {list [llength [info commands]] [llength [info commands ::tmsh::*]] [llength [info procs ::tmsh::*]]}
        names {lrange [lsort [info commands ::tmsh::*]] 0 7}
        rel   {namespace eval ::bnq61 {namespace which -command tmsh::version}}
        call  {set c tmsh::version; $c}
        kids  {lsort [namespace children ::]}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        puts "BNC|$bnc_id|cli|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
}
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `nsex` | `0`, to be recorded (`1 …` if `tmsh::` commands are registered under a real namespace) | n/a | n/a |
| `which` | `0` `::tmsh::version ::tmsh::version ::tmsh::get_field_value` | S if they are ordinary commands in `::tmsh` | same |
| `count` | `0`, to be recorded | n/a | n/a |
| `names` | `0`, to be recorded | n/a | n/a |
| `rel` | `0` `::tmsh::version` | V-cmd (relative-qualified, global fallback), same condition | same |
| `call` | `0`, the BIG-IP version | n/a | n/a |
| `kids` | `0`, to be recorded | n/a | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
