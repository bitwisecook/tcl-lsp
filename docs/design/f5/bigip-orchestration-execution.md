# BIG-IP orchestration execution contract

The library supplies an in-process executor. Callers may dispatch the same
work to workers in other processes or regions using their own queue or
workflow engine. Callers also choose, operate and protect their storage.
Native bindings and caller-hosted services use the same planning and
recovery API. Bindings expose native object and graph types over that
API.
[Native binding types](bigip-registry-architecture.md#native-binding-types)

The contracts below describe the proposed extension points.
The existing fixture executor and local Unix estate journal are available
today. Live appliance writes remain disabled.

## Execution boundaries

| Layer | Owns |
| --- | --- |
| Application | Release and stage state, traffic exposure limits, observation windows, gate decisions, holds and recovery policy. Submits a referenced estate plan for each change. |
| Estate | Dependency ordering, configuration authority claims, publication barriers, compensation, convergence and retirement decisions. Issues qualified work and decides which receipts let dependent steps proceed. |
| Managed adapter | A worker job scoped to one authority, writer, driver and operation. Rechecks local preconditions, executes a qualified native transaction or command, and returns delivery and verification evidence. |
| Driver | A native protocol exchange and its delivery state. |
| Integrator | Hosts the processes and provides dispatch, journal and claim storage, credential resolution, and telemetry adapters. |

Callers can run the whole stack in one process or split at the application
to estate and estate to worker boundaries. A caller-hosted service can
expose the API remotely. The library's executor uses the same commands
and transition rules as distributed deployments, including in-process
tests. Backpressure and routing can limit activity per authority and
region. Independent authorities can make progress concurrently when
dependencies and publication barriers allow it.

## Pluggable interfaces

| Interface | Contract |
| --- | --- |
| Dispatch | Deliver a versioned work reference with at-least-once semantics. Work can arrive late, twice, or out of order. Support bounded retries of dispatch, and surface a job that has exhausted delivery. Queue acknowledgement follows durable recording of the outcome or proof that the delivery is already settled. |
| Journal and claims | Durably load state, apply compare-and-set transitions against an expected revision, and check the current ownership epoch in the same transaction as a guarded checkpoint. Commit state and dispatch intent atomically. Give competing coordinators a single consistent view of claims for the same authority or application scope. |
| Credentials | Resolve protected references on the worker, scoped to the principal, authority and operation. Revalidate effective capability and target identity before submission. |
| Telemetry | Return scoped observations with source, time window, units, denominator, coverage and freshness. Preserve enough evidence to reproduce the gate decision. |

Redis Streams and RabbitMQ can implement dispatch. ZeroMQ can carry work
when the integration also supplies the delivery and recovery guarantees
above. A workflow engine such as Temporal can handle dispatch, timers and
workflow scheduling. It must preserve the same transition and recovery
semantics, with one authoritative checkpoint for each decision. The
library ships no broker or remote storage adapter. Its current local
journal has a single-host scope.
[Local estate journal](bigip-estate-operations.md#journal-operation-and-recovery)

## Commands, checkpoints and receipts

Use a stable run ID, plan ID and digest, step ID and operation ID. A
delivery ID identifies a queue delivery. An attempt ID identifies one
permitted native submission. Retrying dispatch keeps the operation and
attempt IDs. A newly qualified native attempt gets a new attempt ID,
after the previous attempt has a definitive outcome and readback still
calls for a write. Compensation is a separate operation linked to the
forward receipt. Reject a duplicate operation ID with a different intent
digest.

Bind mutable work to the authority and designated writer, driver and
target build, expected baseline or absence epoch, ownership epoch,
capability requirements and deadline. Include a protected payload
reference and digest where the body contains rule text or before-images.
Jobs carry credential references. Workers validate the intent against
the current checkpoint and use only the referenced plan data. A changed
target, expired baseline or mismatched plan returns a structured blocked
outcome.

A receipt carries the correlated IDs, delivery state, outcome, observed
revision or absence, and convergence or drain evidence as required.
Persist native transaction handles and evidence references when
available. Report accepted, verified, refused, superseded and unresolved
states with a reason and the original diagnostic where available.
Deadline, cancellation and infrastructure failures remain visible as
separate outcomes. An outcome can require later readback.

Version the public command, receipt and checkpoint schemas independently
of the queue and the native appliance API. Define compatible additions,
reject unknown commands before execution, and retain readers or an
explicit migration for recoverable older checkpoints. Bindings use
these schemas and the same operation identifiers. Rust struct layout,
database row layout and broker message IDs stay internal to their
respective implementations. Public submission returns a run ID. Status,
hold, resume and rollback target that ID and work after a client restart.
A repeated submission with the same caller idempotency key and plan
digest returns the existing run. A conflicting submission fails with a
structured error.

## Recovery and ownership

1. The coordinator checkpoints a qualified intent and a pending dispatch
   record in one durable update. A relay may publish it again if it loses
   the broker acknowledgement. The worker uses the same operation and
   attempt IDs for either delivery.
2. The worker checks the checkpoint, capability, ownership epoch and
   device baseline. It records that submission may occur before sending
   the first native mutation. A redelivery of an already recorded
   outcome returns that receipt. Work already in submission goes through
   reconciliation.
3. Record the outcome durably before acknowledging the delivery. An
   unresolved outcome can be acknowledged once the journal records the
   need for reconciliation alongside its dispatch intent. Reconcile a
   lost commit response using the original fence or attempt receipt,
   native state where available, and object readback. An identical
   desired value alone cannot identify the winning attempt.
4. The coordinator advances only from a matching verified receipt and
   the required convergence or health evidence. Cancellation stops new
   submissions. A possibly submitted operation still needs reconciliation.
   Failed rollouts compensate in reverse dependency order and keep any
   paths that unresolved or undrained traffic may still use.
5. If storage becomes unavailable or a checkpoint result is ambiguous,
   stop issuing mutations. Read the last authoritative checkpoint and
   reconcile before resuming. Storage recovery and queue redelivery can
   happen independently.

An application holds a release claim for its overlapping traffic scope
across observation windows. Estate acquires the required authority claims
before mutation and retains claims needed to reconcile unresolved work.
The storage adapter can acquire the required claim set atomically, or
acquire in a consistent order and release partial acquisitions on
contention before dispatching mutations. Returning to an application
observation window can release estate claims after a stage settles.
The next stage rechecks the verified serving baseline.

A worker's delivery lease and an estate authority claim serve different
purposes. A lease expiry lets another process recover durable intent.
The previous process might still have sent or be able to send a native
write. An ownership epoch protects journal transitions. Mutation safety
also requires qualified appliance-side protection, or evidence that the
previous writer is quiescent and its attempt has settled. If recovery
cannot establish those conditions, keep the authority blocked. Across
regions, a partition that cannot contact authoritative storage cannot
authorize new writes. Replica lag and queue acknowledgements cannot
establish write ownership.
[Cooperative transaction fencing](bigip-21-transaction-fencing.md)

## Contract tests

Exercise the same transitions with the in-process executor and a test
dispatcher and store that simulate duplicates, out-of-order receipts,
competing claims and interrupted checkpoints. Cover crashes after
checkpointing intent, after publishing, after the device commits, and
after recording a receipt but before acknowledging the queue. Verify
that a stale worker cannot advance state, unresolved work holds its
dependencies, and an independent authority can still progress.

Use a controlled clock for release windows and deadlines. Cover stale,
missing and late telemetry, resume during an observation window, and
promotion only after checking evidence provenance and scope. Replay an
older checkpoint and reject incompatible work before submitting any
mutation. Run these tests with fixtures. Qualifying a queue or storage
adapter does not qualify a native appliance write.
