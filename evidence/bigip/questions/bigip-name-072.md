# BIGIP-NAME-072: Is a plain variable set in `CLIENT_ACCEPTED` (or `RULE_INIT`) readable in a later `HTTP_REQUEST` of the same connection, and gone on a new connection? Does `global x` in an event link to a variable shared by every connection on the TMM?

- **Status:** answered on 21.1
- **Asked by:** `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-072
- **Waiting on it:** the naming layer (`NativeNameProtocol`, `BigIpExecutionContext`); see the work order
- **Releases wanted:** 21.x only (owner decision, 28 November 2026); 17.1.x and 17.5.x are out of scope for now

## Why it is asked

IRULE4003 (a variable read in one event and set in another), IRULE5001 (a debug flag set in a setup event is not unset) and IRULE6001 (`global` and `::` names are shared across connections) rest on these, through the connection scope (`rust/tcl-compiler/src/connection_scope.rs`). The test-scrub ledger keeps those tests on this check. Not measured.

## What is needed

Is a plain variable set in `CLIENT_ACCEPTED` (or `RULE_INIT`) readable in a later `HTTP_REQUEST` of the same connection, and gone on a new connection? Does `global x` in an event link to a variable shared by every connection on the TMM?

## Procedure

The cases named in the evidence, run with [`scripts/dev/bigip-probes/bq`](../../../scripts/dev/bigip-probes/bq/README.md).

## Answers

| Date | Release | Context | Result | Evidence |
|---|---|---|---|---|
| 2026-11-28 | 21.1.0.1 build 0.0.26 | TMM | Loader results per rule: [[0, 0]]. Lines: BNC\|BIGIP-NAME-072\|tmm0\|conn\|1\|39284\|glob\|1; BNC\|BIGIP-NAME-072\|tmm0\|conn\|1\|39298\|glob\|2 | [check-072-tmm](../../tcl/bigip-bq-check-072-tmm.md) |

All evidence files for this question:

- [check-072-tmm](../../tcl/bigip-bq-check-072-tmm.md)

## Original question text

Copied verbatim from the source document when the question moved here (2026-11-28), including its procedure, so the check can be rerun on another release.

From `docs/work/name-handling/bigip-name-checks.md` BIGIP-NAME-072:

````markdown
#### BIGIP-NAME-072 — A plain variable across the events of one connection, and `global`

- **Question.** Is a plain variable set in `CLIENT_ACCEPTED` (or `RULE_INIT`) readable in a later `HTTP_REQUEST` of the same connection, and gone on a new connection? Does `global x` in an event link to a variable shared by every connection on the TMM?
- **Why the toolchain needs it.** IRULE4003 (a variable read in one event and set in another), IRULE5001 (a debug flag set in a setup event is not unset) and IRULE6001 (`global` and `::` names are shared across connections) rest on these, through the connection scope (`rust/tcl-compiler/src/connection_scope.rs`). The test-scrub ledger keeps those tests on this check. Not measured.
- **Environments.** TMM, one virtual server, two HTTP requests on one keep-alive connection, then one request on a new connection.

```tcl
when CLIENT_ACCEPTED {
    if {![info exists bnq72conn]} { set bnq72conn [TCP::client_port] }
    global bnq72glob
    if {![info exists bnq72glob]} { set bnq72glob 0 }
    incr bnq72glob
}
when HTTP_REQUEST {
    global bnq72glob
    log local0. "BNC|BIGIP-NAME-072|tmm[TMM::cmp_unit]|conn|[info exists bnq72conn]|[expr {[info exists bnq72conn] ? $bnq72conn : {}}]|glob|$bnq72glob"
}
```

| Label | Expected by the checks | Basis |
| --- | --- | --- |
| `conn` on both requests of the first connection | `1` and that connection's client port | IRULE4003/IRULE5001 claim |
| `conn` on the second connection | `1` and the new connection's port | IRULE4003 claim |
| `glob` | counts every connection on the TMM | IRULE6001 claim |

| Observed result | BIG-IP build | Environment | Date | Verdict |
|---|---|---|---|---|
| | | | | |
````


## What the answers mean

See the evidence lines; the check's own expectation table in the work order states what each outcome means.

## Still open

Nothing for 21.x.
