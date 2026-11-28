# BIGIP-NAME-053: Do `HTTP::header`, `IP::client_addr`, `TMM::cmp_unit` live in Tcl namespaces `::HTTP`, `::IP`, `::TMM`, and are they visible to `namespace which`, `info commands` and `namespace origin`?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-053
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`docs/design/contracts/namespace-model.md` §2 and `ProtocolNamespaceSpec` (`rust/tcl-registry/src/profiles.rs`) treat `HTTP::` and friends as command prefixes, not Tcl namespaces. A user namespace that shadows them, and `::HTTP::method` working, suggest real namespaces.

## What is needed

Do `HTTP::header`, `IP::client_addr`, `TMM::cmp_unit` live in Tcl namespaces `::HTTP`, `::IP`, `::TMM`, and are they visible to `namespace which`, `info commands` and `namespace origin`?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM RULE_INIT | Differs from the tclsh 8.4.13 control in `count` (F5 `0\|152 31 31 0`, control `0\|85 0 0 0`), `fromns` (F5 `0\|::HTTP::header`, control `0\|`), `names` (F5 `0\|::HTTP::close ::HTTP::collect ::HTTP::cookie ::HTTP::disable ::HTTP::enable ::HTTP::fallback ::HTTP::has_responded ::HTTP::header`, control `0\|`), `nsex` (F5 `0\|1 1 1 1`, control `0\|0 0 0 0`), `origin` (F5 `0\|0 ::HTTP::header`, control `0\|1 {invalid command name "HTTP::header"}`), `which` (F5 `0\|::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit`, control `0\|{} {} {} {}`) | [check-053-tmm](../../tcl/bigip-bq-check-053-tmm.md) · [check-053-tclsh84](../../tcl/bigip-bq-check-053-tclsh84.md) |

All evidence files for this question:

- [check-053-tclsh84](../../tcl/bigip-bq-check-053-tclsh84.md)
- [check-053-tmm](../../tcl/bigip-bq-check-053-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-053:

````markdown
#### BIGIP-NAME-053 — Are protocol commands real namespaced commands?

- **Question.** Do `HTTP::header`, `IP::client_addr`, `TMM::cmp_unit` live in Tcl namespaces `::HTTP`, `::IP`, `::TMM`, and are they visible to `namespace which`, `info commands` and `namespace origin`?
- **Why the toolchain needs it.** `docs/design/contracts/namespace-model.md` §2 and `ProtocolNamespaceSpec` (`rust/tcl-registry/src/profiles.rs`) treat `HTTP::` and friends as command prefixes, not Tcl namespaces. A user namespace that shadows them, and `::HTTP::method` working, suggest real namespaces.
- **Environments.** TMM `RULE_INIT`.
- **Already on record.** 21.1.0.1 TMM: a user proc `::ns::HTTP::method` shadows `HTTP::method` when called from `::ns`; `::HTTP::method` is found (`Invalid context` in `RULE_INIT`, `GET` in `HTTP_REQUEST`) (`protocol-relative-user-shadow`, `protocol-absolute-native`: `evidence/tcl/bigip-log-nh20261012broad1-tmm-RULE_INIT-14.md`, `…-15.md`, `…broad2-tmm-traffic-event-*.md`). Namespace existence and inventories not measured.

```tcl
when RULE_INIT {
    set bnc_id BIGIP-NAME-053
    set bnc_obs {
        nsex   {list [namespace exists ::HTTP] [namespace exists ::IP] [namespace exists ::TCP] [namespace exists ::TMM]}
        which  {list [namespace which -command HTTP::header] [namespace which -command ::HTTP::header] [namespace which -command IP::client_addr] [namespace which -command TMM::cmp_unit]}
        count  {list [llength [info commands]] [llength [info commands HTTP::*]] [llength [info commands ::HTTP::*]] [llength [info procs ::HTTP::*]]}
        names  {lrange [lsort [info commands ::HTTP::*]] 0 7}
        origin {list [catch {namespace origin HTTP::header} m] $m}
        fromns {namespace eval ::bnq53 {namespace which -command HTTP::header}}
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
| `nsex` | `0` `1 1 1 1` | S if the commands were registered with qualified names (a C command created as `HTTP::header` lives in namespace `::HTTP`) | same |
| `which` | `0` `::HTTP::header ::HTTP::header ::IP::client_addr ::TMM::cmp_unit` | S, same condition | same |
| `count` | `0`, to be recorded | n/a | n/a |
| `names` | `0`, to be recorded | n/a | n/a |
| `origin` | `0` `0 ::HTTP::header` | S, same condition | same |
| `fromns` | `0` `::HTTP::header` | S, same condition | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

Differs from the 8.4.13 control in: TMM RULE_INIT: count, fromns, names, nsex, origin, which. Per the owner's 2026-11-28 decision the F5 measurement wins; the differences are F5 (or 8.4.6) behaviour. Protocol commands are real commands in real namespaces (`::HTTP::header` and so on); `namespace origin` and `info commands ::HTTP::*` see them.

## Still open

Nothing for 21.x.
