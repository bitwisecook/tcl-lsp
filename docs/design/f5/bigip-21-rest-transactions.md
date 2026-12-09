# BIG-IP 21.1 iControl REST transactions: stale writes are not rejected

This is a sanitised REST transcript from BIG-IP VE 21.1.0.1 build 0.0.26, captured on 2026-12-08 from 18:05 UTC.
It tests whether a queued transaction protects an iRule against a competing writer. The raw exchanges, cleanup
and absence checks are in
[`REST-transactions-20261208T180552Z.md`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/REST-transactions-20261208T180552Z.md).

## Answer

| Run | Precondition carried by the queued iRule PATCH | Competing direct PATCH before commit | Terminal state | Outcome |
| --- | --- | --- | --- | --- |
| control | none | none | `COMPLETED` | Both queued writes applied |
| generation | stale `generation` in the body | yes | `COMPLETED` | Competing write overwritten |
| if-match | nonmatching `If-Match` header | yes | `COMPLETED` | Competing write overwritten |

- A transaction applied the iRule and virtual-server changes together in each run.
- Neither the queued `generation` field nor `If-Match` rejected a stale write. Object GETs returned no `ETag`.
- A REST transaction is therefore not an optimistic-concurrency guard on this build. Any estate-write protection
  needs its own fence, and that fence's duplicate rejection and rollback must be proven separately.

## Method

One disposable iRule and one disabled TCP virtual in `/Common`, the iRule attached, on a documentation-range
address with ARP and ICMP echo disabled. Every request used a new HTTPS connection through the management
listener. The competing PATCH used the same temporary account and omitted the transaction header. Authentication
and cookie values are redacted. Afterwards the virtual, virtual address, rule and temporary account were deleted.
GETs and a tmsh lookup confirmed they were absent.

## Not covered

Direct (non-transaction) conditional PATCH, other endpoint types, a transaction command that fails after an
earlier valid command, duplicate-create rejection, and HA writer changes. The
[profiling probe](https://github.com/bitwisecook/tcl-lsp/blob/codex/bigip-irule-profiling/docs/design/f5/bigip-irule-profiling-probe.md#qualify-cooperative-transaction-fencing)
tracks these as open items.
