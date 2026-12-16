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

### Version and capability discovery

A REST session binds its target dialect to the release and build read
from `sys/version` alongside the local member identity. A version in a
self-link is response provenance. Record the requested API version
separately when a driver selects one. A tmsh session will report its own
surface and use its own evidence rows. Archives remain historical
read-only sources. The archive interface can represent a missing build,
and extracting version metadata from archive inputs is still pending.

The registry lookup reports observed behaviour or a capture gap. A
managed write additionally needs evidence of the provisioned module,
the intended principal's access in the target partition, and the
transaction protection needed by the forward operation and its inverse.
An observed operation leaves all those checks in force.
[Target dialects](bigip-registry-architecture.md#target-dialects-and-operation-evidence)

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

`managed::ReadDriver` is the first common driver contract. It accepts a
writer, native object ID and desired projection. `Plan::inspect` dispatches
per designated writer and returns a result for each read. A historical
archive uses the same contract as a connected REST appliance. Unknown
coverage and a failed read have separate representations. REST read errors
retain the response class, delivery and appliance diagnostic. Collection
pagination stays on the requested REST resource.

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

## Managed names and structured reads

Managed projections use `source` for iRule text and `rule_paths` for the
ordered list attached to a virtual server. The REST wire names are
`apiAnonymous` and `rules`. Existing manifests using either wire name
continue to work. A projection that names the same property twice fails
because the caller supplied two candidates for one value.

A pool's `monitor_policy` groups monitor paths with the policy that uses
them. The modes are `inherit`, `disabled`, `all_of` and `at_least`.
A single monitor uses `all_of` with one path. A quorum keeps its explicit
minimum and ordered paths, including partitions and folders. The archive
driver uses the shared tmsh expression parser. The managed policy also
renders a canonical tmsh expression for a validated change plan. Missing and unfamiliar
forms stay unknown. Qualifying REST reads and writes for other shapes
requires captured pool and member responses.

`ConnectionDriver::connection_table` names four endpoints by their roles
in the flow. `client` connects to `listener`. `appliance` is the
source used by the BIG-IP to connect to `origin`. The REST adapter maps
the two native legs and returns typed IPv4 or IPv6 addresses with route
domains and optional ports. Counters are sent and received from the
appliance's perspective. Missing origin data stays absent. The
connection table reports observations and has no timing or request
identity implied by those tuples.
[Connection response](bigip-21-rest-api-roles.md#step-4-network-observations)

## tmsh over SSH or iControl REST

`TmshDriver` implements the same projected read interface for LTM rules,
virtual servers and pools. It issues a typed `tmsh list` request on a
canonical partition-qualified path. The SSH carrier uses the existing
authenticated exec channel and requires a successful exit with complete
UTF-8 stdout. The iControl REST carrier submits the same typed request to
`/mgmt/tm/util/bash`. It checks the REST envelope and a command-completion
trailer. The carrier is explicit because the utility has different role
requirements from the native REST object endpoints. The current transport
blocks the utility POST before transmission. Live CLI tmsh reads use SSH,
and isolated fixtures exercise the REST command decoder.

The decoder requires one complete stanza matching the requested kind and
path. It uses the same configuration parser and field projections as
the archive adapter. Missing or unsupported fields remain unknown. A
tmsh content digest identifies the preview output. It cannot serve as an
appliance revision for a checked mutation, and the driver grants no
write capabilities.

See the [tmsh topic reference](https://clouddocs.f5.com/cli/tmsh-reference/latest/),
the [tmsh example](../../kcs/features/kcs-feature-f5-cli.md#read-an-object-through-tmsh)
and the [lab evidence register](bigip-lab-evidence-register.md).

## Planning object and relationship mutations

The shared value model names object create, update and delete separately.
A checked operation exposes its forward and inverse forms from the observed
projection. Creating pairs with deleting. Deleting pairs with recreating from
the complete before-image. Updates pair with restoring the previous fields.
The adapter qualifies the two forms for the resource, backend and credentials
before the coordinator submits any writes.

An update can set a scalar, replace a collection, or add or remove entries.
The first typed collection planner covers virtual server iRule attachments.
It accepts qualified rule paths, appends new entries in order, removes the
specified entries, and can replace the whole list, including with an empty
list. The REST plan uses an exact ordered replacement in both directions.
Its inverse restores the original order. Repeating an already satisfied edit
produces an unchanged plan.

For keyed subcollections such as pool members, the adapter needs to preserve
each member's complete restorable fields and identify it independently of
its mutable settings. Qualify collection replacement, per-member changes,
explicit empty lists and atomic batching by backend and resource. Their
native lowering and write qualification are pending. Object and collection
plans alone grant no write capability.
[REST and tmsh capture matrix](bigip-irule-profiling-probe.md#qualify-object-mutations-in-icontrol-rest-and-tmsh)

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

## Scoped worker operations

One worker operation targets a configuration authority and its designated
writer. The worker validates the current intent and qualifications,
performs the local operation, and records a receipt for the orchestrator.
An uncertain submission enters readback and reconciliation. Redelivery
can return an existing receipt or continue that reconciliation.

Both the in-process executor and a caller's distributed transport use
this worker boundary. Estate owns cross-authority ordering and compensation.
Application owns the release and its traffic gates.
[Worker protocol](bigip-orchestration-execution.md#commands-checkpoints-and-receipts)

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


## Catalogued REST reads

The REST driver loads a sorted catalog generated from the same resolver,
vendor and dynamic-template data as the endpoint manual. Its typed read
adapter takes a response contract and returns a device-stamped result
through the existing REST classification and pagination rules. Endpoint
discovery supplies no RBAC grant, lifecycle ownership or restorable
before-image. Estate still uses qualified object projections.
[Driver API and example](https://github.com/bitwisecook/bigip-control-rs/blob/main/wrapper/layers/rest-protocol.md#catalogued-v21-reads)
