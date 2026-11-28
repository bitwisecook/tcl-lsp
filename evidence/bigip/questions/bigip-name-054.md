# BIGIP-NAME-054: Is `HTTP::method` reachable from a user namespace and from a proc, does a user proc `::ns::HTTP::method` shadow it from inside `::ns`, and does the absolute name bypass the shadow?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-054
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

If protocol commands follow ordinary relative-qualified lookup, the resolver must apply `command_resolution_candidates` to them too, and a same-named user namespace changes the target.

## What is needed

Is `HTTP::method` reachable from a user namespace and from a proc, does a user proc `::ns::HTTP::method` shadow it from inside `::ns`, and does the absolute name bypass the shadow?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines:  | [check-054-tmm](../../tcl/bigip-bq-check-054-tmm.md) |

All evidence files for this question:

- [check-054-tmm](../../tcl/bigip-bq-check-054-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-054:

````markdown
#### BIGIP-NAME-054 — Protocol commands from other namespaces and procs; user shadowing

- **Question.** Is `HTTP::method` reachable from a user namespace and from a proc, does a user proc `::ns::HTTP::method` shadow it from inside `::ns`, and does the absolute name bypass the shadow?
- **Why the toolchain needs it.** If protocol commands follow ordinary relative-qualified lookup, the resolver must apply `command_resolution_candidates` to them too, and a same-named user namespace changes the target.
- **Environments.** TMM `HTTP_REQUEST` (lab virtual server, send a `GET`).
- **Already on record.** 21.1.0.1 TMM HTTP_REQUEST: shadow returns the user proc; `::HTTP::method` and a computed `::HTTP::method` return `GET` (`evidence/tcl/bigip-log-nh20261012broad2-tmm-traffic-event-*.md`).

```tcl
when HTTP_REQUEST {
    set bnc_id BIGIP-NAME-054
    set bnc_obs {
        plain  {HTTP::method}
        abs    {::HTTP::method}
        inns   {namespace eval ::bnq54 {HTTP::method}}
        inproc {proc ::bnq54::bnq54p {} {HTTP::method}; ::bnq54::bnq54p}
        shadow {namespace eval ::bnq54::HTTP {}; proc ::bnq54::HTTP::method {} {return SHADOW}; namespace eval ::bnq54 {HTTP::method}}
        absns  {namespace eval ::bnq54 {::HTTP::method}}
    }
    set bnc_w {foreach n [namespace children :: ::bnq*] {namespace delete $n}; foreach c [info commands ::bnq*] {rename $c {}}; foreach v [info vars ::bnq*] {catch {unset $v}}}
    catch {uplevel #0 $bnc_w}
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    catch {uplevel #0 $bnc_w}
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `plain` | `0` `GET` | S (ordinary lookup of a command in `::HTTP`) | same |
| `abs` | `0` `GET` | S | same |
| `inns` | `0` `GET` | V-cmd (relative-qualified, global fallback) | same |
| `inproc` | `0` `GET` | V-cmd | same |
| `shadow` | `0` `SHADOW` | V-cmd | same |
| `absns` | `0` `GET` | V-cmd | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
