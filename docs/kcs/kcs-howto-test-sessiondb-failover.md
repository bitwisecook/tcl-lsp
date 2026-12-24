# KCS: How do I test SessionDB failover?

> **Audience:** User
> **Type:** How-To

## Applies to

iRule Event Orchestrator

## Question

How do I check whether an iRules `table` entry survives a TMM failure?

## Before you start

Configure at least two TMMs with `::orch::configure_tests -tmm_count 3`.
Configure mirroring in the test setup or body so it applies after the
per-test reset.

## Answer

1. Enable a surviving cluster copy, write an entry and fail its owner.

   ```tcl
   ::orch::sessiondb_mirror cluster
   table set counter 1 30
   ::orch::tmm_down [::orch::sessiondb_owner counter]
   ::orch::assert_equal [table lookup -notouch counter] 1 "Entry survived"
   ```

2. Use `::orch::sessiondb_advance 30` to advance the test clock.
   The entry expires at its original deadline.
3. To test a copy on a standby peer, choose the traffic group with
   `::orch::sessiondb_scope name` and use `::orch::sessiondb_mirror peer`
   before writing the entry. After failing its owner, check that lookup
   is empty. Then call `::orch::sessiondb_failover` for that group and
   check that the entry is available.

## How to tell it worked

After a cluster failure, the entry is readable from its new owner and
keeps its expiry. A traffic-group peer copy becomes readable after
explicit promotion.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md#sessiondb)
- [SessionDB simulation contract](../design/contracts/irule-test-framework.md#sessiondb-placement-and-failure)
