# BIGIP-NAME-066: Are the `iapp::` helper commands Tcl procs in a real `::iapp` namespace supplied by a package, and are they reachable from another namespace?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-066
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

The registry lists `iapp::*` commands (`rust/tcl-registry/src/commands/iapps/iapp__*.rs`). If they are procs defined with relative names inside `namespace eval`, the tmsh proc-placement behaviour (BIGIP-NAME-041) decides where they really are.

## What is needed

Are the `iapp::` helper commands Tcl procs in a real `::iapp` namespace supplied by a package, and are they reachable from another namespace?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | iApp | Ran; no stock control for this area (work order section 2.5). Lines: `pkg` 0\|0 1.5.3 1; `procs` 0\|19 19 {::iapp::apm_config ::iapp::conf ::iapp::debug ::iapp::destination ::iapp::downgrade_template ::iapp::get_ca_certs}; `which` 0\|::iapp::conf ::iapp::conf {}; `rel` 0\|::iapp::conf; `vars` 0\| | [check-066-iapp](../../tcl/bigip-bq-check-066-iapp.md) |

All evidence files for this question:

- [check-066-iapp](../../tcl/bigip-bq-check-066-iapp.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-066:

````markdown
#### BIGIP-NAME-066 — The `iapp::` procs

- **Question.** Are the `iapp::` helper commands Tcl procs in a real `::iapp` namespace supplied by a package, and are they reachable from another namespace?
- **Why the toolchain needs it.** The registry lists `iapp::*` commands (`rust/tcl-registry/src/commands/iapps/iapp__*.rs`). If they are procs defined with relative names inside `namespace eval`, the tmsh proc-placement behaviour (BIGIP-NAME-041) decides where they really are.
- **Environments.** iApp implementation.
- **Already on record.** 21.1.0.1: `package names` in iApp implementation and iCall includes `iapp` (`evidence/tcl/bigip-r2286l-s-package.md`). Nothing else measured.

```tcl
sys application template /Common/bnc_a66 {
  actions { definition {
    implementation {
        set bnc_id BIGIP-NAME-066
        set bnc_obs {
            pkg   {list [catch {package present iapp} m] $m [namespace exists ::iapp]}
            procs {list [llength [info procs ::iapp::*]] [llength [info commands ::iapp::*]] [lrange [lsort [info procs ::iapp::*]] 0 5]}
            which {list [namespace which -command iapp::conf] [namespace which -command ::iapp::conf] [namespace which -command ::conf]}
            rel   {namespace eval ::bnq66 {namespace which -command iapp::conf}}
            vars  {lrange [lsort [info vars ::iapp::*]] 0 7}
        }
        set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
        catch {uplevel #0 $bnc_w}
        foreach {bnc_l bnc_s} $bnc_obs {
            set bnc_rc [catch {uplevel #0 $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
            tmsh::log err "BNC|$bnc_id|iapp|$bnc_l|$bnc_rc|$bnc_r"
        }
        catch {uplevel #0 $bnc_w}
    }
    presentation { }
  } }
}
sys application service /Common/bnc_a66_svc { template /Common/bnc_a66 }
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `pkg` | `0`, to be recorded | n/a | n/a |
| `procs` | `0`, to be recorded | n/a | n/a |
| `which` | `0` `::iapp::conf ::iapp::conf {}` | S if `iapp::conf` is a proc in `::iapp` | same |
| `rel` | `0` `::iapp::conf` | V-cmd, same condition | same |
| `vars` | `0`, to be recorded | n/a | n/a |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

No stock control applies; the lines are the answer.

## Still open

Nothing for 21.x.
