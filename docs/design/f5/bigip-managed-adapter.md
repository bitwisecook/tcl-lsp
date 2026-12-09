# Managed BIG-IP appliance adapter

The managed adapter exposes consistent objects, statistics, commands and
transactions for one appliance. The estate coordinator composes these
operations across configuration authorities. The first driver uses iControl
REST. Other drivers can use iControl SOAP or tmsh when the deployment policy
and target qualify the operation.
[REST wire and response contract](bigip-rest-response-contract.md) ·
[Estate operations](bigip-estate-operations.md)

## Drivers and capabilities

Bind each driver session to an enrolled device identity, build, management
origin and credential profile. Key capabilities by backend, device, build,
module, kind, operation and authenticated scope. Route advertisement is
discovery evidence. Exercise the operation and independently verify its
effect before qualifying a write. Keep unqualified capability, role denial
and unreachable device distinct.

| Driver | Mapping | Qualification |
| --- | --- | --- |
| iControl REST | Objects, collection pages, stats envelopes, command results, transactions and file transfers | Apply operation-specific decoders and the transcript-backed classification table. |
| iControl SOAP | Object and method results, typed faults and native handles | Capture methods, roles, faults and readback. Qualify the transaction boundary per operation. |
| tmsh | Structured object and command output through a configured session | Interpret exit status and output separately. Qualify parsers, side effects and native transaction semantics by operation. |
| Scripted fixture | Recorded exchanges, expected ordering and injected communication failures | Exercise the managed contract and estate coordinator offline. |

Select a driver explicitly and include it in evidence. A deployment can
restrict operations to REST. The existing fetch policy can select SSH after
a proven pre-send failure where configured. An uncertain mutation stays
bound to its original target and backend for recovery. Reconnects and
backend switches require fresh identity and capability checks. Cached
baselines remain scoped to the device and revision namespace that issued them.

## Managed operations

| Family | Guarantee |
| --- | --- |
| Identity | Identify objects by configuration authority, module, kind and partition, with a typed native path or opaque ID. Drivers own wire encoding and native links. |
| Read and list | Return snapshots with identity, revision, coverage, provenance and warnings. A point read distinguishes present, verified absent and unknown. An incomplete collection cannot prove absence. |
| Create, update and delete | Validate writable fields and preserve ordered relationships and unknown fields. Checked desired-state operations skip writes already satisfied, qualify a baseline before mutation, then verify readback. Creation needs an absence epoch. |
| Traffic allocation | Expose native, checked routing and selection capabilities with explicit scope, traffic unit, configured weights, persistence and readback. Return eligible targets and observed traffic with provenance where a qualified operation supplies them. |
| Statistics | Report dimensions, units, counter or gauge semantics, precision, clock domain, and sample provenance. Mark unavailable metrics and resets explicitly. Compare compatible samples. |
| Commands | Use named operations with typed inputs, privileges, side effects and output decoding. Distinguish acknowledgement from completion. Return opaque job handles for async commands. Save and sync disclose the scope affected. |
| Transactions | Expose begin, enqueue, inspect order, submit, inspect and abort where supported. Bind handles to their originating driver and device. Advertise actual scope and atomic rollback only where qualified. A sequence of independent writes cannot acquire atomicity from this interface. |
| Artefacts | Expose named acquisition and retrieval, completion checks, bounded streaming, provenance and owned cleanup for SCF, UCS, QKView and supported capture formats. Local parsing and archive handling remain with their existing libraries. |
| Logs and profiling | Expose scoped reads and named capture operations. Manage the per-device queue, expiry, stop, collection and recovery here. [Profiler workflow](bigip-irule-profiler-v1.md) |

Use registry-backed types for managed object projections and validation.
Preserve wire data at the driver boundary and retain provenance on
unmodelled observations. Qualified write projections report which fields
can be restored. [Typed BIG-IP object model](bigip-registry-architecture.md#managed-object-projections)

Record delivery separately from the result. Use common classes for accepted,
empty, verified absence, denied, unauthenticated, rejected, busy and
unrecognised. Preserve the original backend diagnostic and provenance.
An answered command can still have an unknown effect. Return checked
mutation outcomes of unchanged, applied, superseded, refused or uncertain,
with enough evidence to recover. Retry qualified reads within bounds.
Reconcile a possibly submitted write without issuing a second mutation.

## Write qualification and reconciliation

Verify device identity, revision or absence epoch, capability and baseline
lifetime immediately before submission. Expiry requires revalidation. An
attempt that might have reached the appliance remains in recovery after
the deadline. Supply the durable attempt identity recorded by the caller.

The standalone 21.1.0.1 lab qualified an internal data-group fence queued
before a rule-source change in the same transaction. Derive its name from
the resource baseline and carry the attempt identity in the receipt.
Verify queue order and correlate fence and object readback to distinguish
the winner, rejection, pending outcome and subsequent overwrite. Update the
per-object lifecycle marker atomically with create and delete. Its generation
identifies the absence epoch. The current REST contract requires a verified
absence envelope. The observed kindless 404 still needs a contract decision.
[Transaction fencing](bigip-21-transaction-fencing.md) ·
[Verified absence](bigip-rest-response-contract.md#verified-absence)

This layer implements checked sweep for one authority. The coordinator
supplies protected roots, cross-authority references, drain and retention
evidence, and authority to retire. Retiring fences requires proof that
all participating baselines are expired and potentially submitted
transactions are reconciled. Age of the fence alone is insufficient.

## Adoption and acceptance

The current REST-backed managed behaviour spans the API, appliance and
lifecycle modules of tcl-bigip-rest. Existing decoders and fixture tests
move behind the managed interface while wire-shaped calls form its REST
driver. These are interface boundaries. Packaging can follow the code.

Fixture tests cover delivery, unknown error envelopes, missing stats,
partial inventory, expired baselines, duplicate fences, equal desired
values from different writers, lost acknowledgements and recovery after
disconnect. Apply the same contract tests to future drivers, then qualify
their target-specific operations. Live mutation remains disabled.
[Workspace integration](bigip-rest-workspace-sync.md)
