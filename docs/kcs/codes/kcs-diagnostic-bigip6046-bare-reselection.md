# BIGIP6046 — bare reselection can choose the failed member

> **Audience:** User
> **Type:** Diagnostic

## Applies to

all-editors, diagnostic, dataflow

A rule pins a pool member with `pool NAME member ADDRESS PORT`. When that member
fails, a bare `LB::reselect` in `LB_FAILED` can select the same member again,
so the retry does not reach a live one.

Name the alternative: `LB::reselect pool NAME`, or a specific member.

The configuration diagnostic is limited to one attached iRule, literal pool
members, and the factory TCP and HTTP profiles, with default reselection and
service-down settings and no persistence. The behaviour was measured on BIG-IP
VE, TMOS 21.1.0.1 build 0.0.26.
