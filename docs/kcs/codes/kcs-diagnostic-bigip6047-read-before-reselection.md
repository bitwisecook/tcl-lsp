# BIGIP6047 — member read before the queued reselection

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

`LB::reselect` in `LB_FAILED` queues the new selection. An `LB::server` read later
in the same handler still gives the member that failed.

Read the new member in `LB_SELECTED`, which runs if the selection succeeds.

The configuration diagnostic is limited to one attached iRule, literal pool
members, and the factory TCP and HTTP profiles, with default reselection and
service-down settings and no persistence. The behaviour was measured on BIG-IP
VE, TMOS 21.1.0.1 build 0.0.26.
