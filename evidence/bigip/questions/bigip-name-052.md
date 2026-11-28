# BIGIP-NAME-052: In a traffic event, is a bare variable a different cell from the global of the same name, and at which level does the event body run?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-052
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

`AuthoredObservedFrameStorageContext` (`rust/tcl-runtime-api/src/authored_tmm.rs`) models event-frame storage for the measured scope only; the analyser must not link `$x` and `$::x` in an event if they are different cells.

## What is needed

In a traffic event, is a bare variable a different cell from the global of the same name, and at which level does the event body run?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines:  | [check-052-tmm](../../tcl/bigip-bq-check-052-tmm.md) |

All evidence files for this question:

- [check-052-tmm](../../tcl/bigip-bq-check-052-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-052:

````markdown
#### BIGIP-NAME-052 — Event-local variables against `::` globals

- **Question.** In a traffic event, is a bare variable a different cell from the global of the same name, and at which level does the event body run?
- **Why the toolchain needs it.** `AuthoredObservedFrameStorageContext` (`rust/tcl-runtime-api/src/authored_tmm.rs`) models event-frame storage for the measured scope only; the analyser must not link `$x` and `$::x` in an event if they are different cells.
- **Environments.** TMM `HTTP_REQUEST` (lab virtual server).
- **Already on record.** Build 0.0.26: a variable set in `CLIENT_ACCEPTED` is readable in later events of the connection; ordinary globals are per TMM and demote the virtual server from CMP (`bigip-procedure-owner-route.md`, `bigip-static-state-tmm-locality.md`). The local/global identity question is not recorded as a result.
- **Note.** iRules documentation describes event variables as connection-local, which predicts `same` = `1 0`, `glob` = `LOCAL GLOBAL`, `up0` = `0`. That outcome is a `differs` verdict against the 8.4 column and is the expected one.

```tcl
when HTTP_REQUEST {
    set bnq52 LOCAL
    set bnc_id BIGIP-NAME-052
    set bnc_obs {
        frame {list [info level] [namespace current]}
        same  {list [info exists bnq52] [info exists ::bnq52]}
        up0   {uplevel #0 {info exists bnq52}}
        vars  {list [info locals bnq52*] [info vars bnq52*] [info globals bnq52*]}
        glob  {set ::bnq52 GLOBAL; set r [list $bnq52 $::bnq52]; catch {unset ::bnq52}; set r}
    }
    foreach {bnc_l bnc_s} $bnc_obs {
        set bnc_rc [catch {eval $bnc_s} bnc_r]; regsub -all {[\r\n]+} $bnc_r { / } bnc_r
        log local0. "BNC|$bnc_id|tmm[TMM::cmp_unit]|$bnc_l|$bnc_rc|$bnc_r"
    }
    HTTP::respond 200 content "BNC $bnc_id [TMM::cmp_unit]" Connection close
}
```

| Label | Tcl 8.4 (`rc`, result) | Basis | Tcl 8.6 / 9.0 |
|---|---|---|---|
| `frame` | `0` `0 ::` | S (tclsh global level) | same |
| `same` | `0` `1 1` | S (at the global level a bare name is the global) | same |
| `up0` | `0` `1` | S | same |
| `vars` | `0` `{} bnq52 bnq52` | S | same |
| `glob` | `0` `GLOBAL GLOBAL` | S | same |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
