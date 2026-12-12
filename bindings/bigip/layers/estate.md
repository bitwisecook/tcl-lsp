# Estate orchestration

[Stack manual](README.md) · [Estate API](../rendered/rust-api/tcl_bigip_rest/estate/index.md)

Estate coordinates changes across configuration authorities. A planned
serving path can include pool members and an LTM listener, then a DNS
server virtual, DNS pool and wide IP. Each authority identifies a
configuration domain and a designated writer. Two devices with matching
object names need explicit authority membership before sharing a plan.

## Build and inspect a plan

1. Declare the application, revision, authorities and writers, sites,
   publication object, desired objects and their dependencies.
2. Build a `Plan`. It checks supported topology, authority ownership,
   object identity, dependencies and ordering. Dependencies come before
   their consumers, with publication after its serving paths.
3. Supply observations from fixtures or qualified readers. `Plan::inspect`
   retains per-object errors. `Plan::preview` returns create, update,
   already-satisfied or blocked actions and reasons. A preview is
   declarative and omits sensitive deployed and desired configuration values.
4. For execution, `VirtualTransaction::check` checks every forward and
   inverse operation with the designated writer before any write or
   checkpoint. Archive evidence can inform planning. It cannot qualify a
   live write.

```sh
f5-query estate-plan docs/design/f5/examples/checkout-estate.json
```

Use the [checkout estate fixture](../../../docs/design/f5/examples/checkout-estate.json)
to see how the east listener and DNS publication reference their prerequisites.

## Virtual transaction and compensation

A virtual transaction spans authorities. Native commits are scoped to the
writer and service that executes them. The coordinator preflights the whole
plan, checkpoints intent, submits locally, and verifies the resulting object
and serving readiness before continuing. A local receipt covers an
individual attempt. It cannot make the overall plan atomic across devices.

On failure, the coordinator reconciles unresolved submissions and
compensates applied steps in reverse dependency order. For example, a wide
IP refusal after verified LTM changes triggers the LTM inverse operations.
When a client-facing step may still serve traffic, its dependencies are
protected while independent paths can recover. An error carries the
original cause and pending IDs. Treat a non-empty pending list as recovery
work. A completed rollback and a successful forward deployment are distinct
journal states. A corrected revision can roll forward from a reconciled
checkpoint of the same application, using a different revision.

## Journalling and workers

| API | Responsibility |
| --- | --- |
| `Backend` | Observe, qualify, submit, verify, verify restored state and confirm drain for one authority. |
| `Router` | Bind backend workers by authority and refuse a changed writer configuration. |
| `JournalStore` | Persist the exact intent and checkpoint changes with exclusive coordination rights. Storage failure stops further writes. |
| `DurableJournal` | Unix implementation that atomically stores encrypted checkpoints and authority claims in a caller-owned directory. It takes a caller-supplied 32-byte key. Restart recovery requires the same plan, key and durable store. |

Treat before-images and checkpoints as configuration secrets. Reserve
configuration save and HA sync as separate authority operations. They can
persist or propagate unrelated pending changes. Group writer failover,
service-specific ASM/WAF apply and GTM sync require further qualification.
[Execution and ownership contract](../../../docs/design/f5/bigip-orchestration-execution.md#recovery-and-ownership) · [Estate design](../../../docs/design/f5/bigip-estate-operations.md#apply-roll-forward-and-roll-back)

## Retirement

Retirement uses a complete, fresh inventory with directed references,
active roots, retention and drain evidence. Preview marks reachable or
protected objects and finds eligible owned candidates. A sweep rechecks
ownership, references and the baseline before scheduling an individual
delete. Keep shared, borrowed and unresolved dependencies until their
owners and readers have settled.
[Retirement reference](../rendered/rust-api/tcl_bigip_rest/estate/struct.Retirement.md) · [Retire unused objects](../../../docs/design/f5/bigip-estate-operations.md#retire-unused-objects)
