# Which `tmsh::`, `iapp::` and `script::` commands exist in an iApp implementation, a `cli script` and iCall; does `tmsh::run` exist?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/plan.md` Q20; `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-061, BIGIP-NAME-066
- **Waiting on it:** `docs/design/registry/model/361-spectcl-f5-iapps-tmsh.md`
- **Releases wanted:** the releases in public support per F5 K5902 (owner decision, 26 November 2026); 17.1.x, 17.5.x and 21.1.x are pinned for live coverage (plan Q1)

## Why it is asked

The registry's tmsh/iApp command model is unmeasured.

## What is needed

`info commands` and `info procs` for each namespace in each context.

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | cli, iApp, iCall | `tmsh::run` exists in all three. `cli script` has the interactive `tmsh::` set (`add_help`, `begin_transaction`, `display`, …) and `script::run`; iApp and iCall have the `iapp::` procs (`apm_config`, `conf`, `get_items`, `pool_members`, …) and `::iapp::legacy`; iApp adds `tmsh::app_name`, `app_name_path`, `app_template_action`, `app_template_name` variables. Full lists in the evidence. | [inventory-cli](../../tcl/bigip-bq-inventory-cli.md) · [inventory-iapp](../../tcl/bigip-bq-inventory-iapp.md) · [inventory-icall](../../tcl/bigip-bq-inventory-icall.md) |

All evidence files for this question:

- [inventory-cli](../../tcl/bigip-bq-inventory-cli.md)
- [inventory-iapp](../../tcl/bigip-bq-inventory-iapp.md)
- [inventory-icall](../../tcl/bigip-bq-inventory-icall.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/plan.md` Q20:

```markdown
- **Q20. The `tmsh::`, `iapp::` and `script::` inventory.** Run `info commands` in an iApp implementation, a `cli script` and iCall on 17.1, 17.5 and 21.1. Does `tmsh::run` exist? **Open**, for a lab probe ([361](../../design/registry/model/361-spectcl-f5-iapps-tmsh.md)).
```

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

Three related but different surfaces; the registry needs per-context rows.

## Still open

17.1.x and 17.5.x.
