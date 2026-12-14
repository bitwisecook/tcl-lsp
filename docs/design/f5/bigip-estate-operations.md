# BIG-IP estate operations

## Ownership and scope

The estate coordinator plans and executes application operations across
configuration authorities through the [managed adapter](bigip-managed-adapter.md).
The planner and journal use managed identities, observations, capabilities
and receipts. Each enrolled target can select a qualified driver. The
coordinator keeps the plan's chosen backend and device pinned for recovery.
The CLI, report and editor can consume the same topology, preview and results.
The specialised application layer uses these operations for blue/green and
progressive releases. It supplies release policy and decides when to
advance, pause or restore traffic. [Application rollouts](bigip-application-rollouts.md)

| Estate operation | Coordination |
| --- | --- |
| Preview | Resolve topology and authority, choose a writer, expand desired dependencies and show reversibility, capabilities, order and blockers. |
| Apply and resume | Reconcile the journal, stage backends before exposing client traffic, verify each dependency and gate publication on health and convergence. |
| Allocate traffic | Prepare and verify a customer-facing split point and change its allocation across ready downstream deployment paths. |
| Roll forward | Re-plan a corrected revision from reconciled state and preserve the existing serving path through readiness checks. |
| Rollback | Withdraw or restore client-facing publication first, verify propagation and drain traffic, then compensate in reverse dependency order. |
| Remove an application | Withdraw FQDN and front doors before dismantling the server path. Respect shared objects, borrowed dependencies and any retained rollback revision. |
| Retire | Calculate estate holds and protection roots and delegate checked sweep to the managed adapter for each authority. |

An estate inventory describes these independent dimensions.

| Dimension | Examples and use |
| --- | --- |
| Management target | One stable device identity, management origin, software build and credential profile reference. Resolve the responding device before using a cached baseline. |
| Module capability | LTM, BIG-IP DNS (GTM), ASM or Advanced WAF, and AFM are capabilities of a device. Several may be provisioned together. Track inventory, write and verification support independently. |
| Configuration authority | A standalone appliance, an LTM or security configuration sync group, or a BIG-IP DNS sync group. A deployment chooses its writer and verifies replication with the group's own status surface. |
| Traffic placement | A site, an HA traffic group and its current owner, network and route domain, and client/server reachability. Several traffic groups on the same pair can have different owners. |
| Object identity | Configuration authority, module, kind, partition and native identity. LTM uses a full path. ASM or Advanced WAF uses an opaque policy ID. The observation identifies its reporting appliance, revision and freshness. A DNS server virtual and an LTM virtual have separate identities and an explicit link. |

An LTM device service clustering sync group and a BIG-IP DNS sync group can
have different membership, even when some appliances share both roles.
Discover and reconcile both relationships before writes. An HA pair gets a
plan for its shared objects and a verification step for the peer. Distinct
sites get distinct objects and baselines. Block a change to an unknown or
divergent sync group until the intended authority and writer are established.
The current traffic-group owner is a dataplane observation and can move
independently of the configured writer.

Use the existing generated models for BIG-IP object kinds and references.
Add estate links with their provenance and confidence in the topology layer.
Reuse the existing object graph for local references and the report for
presentation. Verify cross-authority links from known identity, discovery
and network placement. Equal names or VIP addresses alone are insufficient.
Archived configurations can seed an offline plan, and a live apply refreshes
affected observations first.
[Device and traffic groups](https://github.com/bitwisecook/bigip-conf-tree-rs/blob/700c4157c3bf7dc7b7aa63dbc9beec34c23b006ca7340d1153519c61bba5c2b9/rust/bigip-conf-tree/src/model/gen/cm.rs) ·
[DNS objects](https://github.com/bitwisecook/bigip-conf-tree-rs/blob/700c4157c3bf7dc7b7aa63dbc9beec34c23b006ca7340d1153519c61bba5c2b9/rust/bigip-conf-tree/src/model/gen/gtm.rs) ·
[Object reference graph](https://github.com/bitwisecook/bigip-conf-tree-rs/blob/700c4157c3bf7dc7b7aa63dbc9beec34c23b006ca7340d1153519c61bba5c2b9/rust/bigip-conf-tree/src/graph.rs) ·
[Report model](https://github.com/bitwisecook/bigip-report/tree/HEAD/report/rust/src/model.rs)

## Use the estate planner

Run `f5-query estate-plan docs/design/f5/examples/checkout-estate.json` for
a JSON preview of dependency order, activation, predicted actions and
per-object blockers. The input contains a `manifest` and an optional
`observed` list of object IDs and observations. The example uses synthetic
observations and deployment values. Treat an omitted observation as unknown.
The payload describes desired state for a backend adapter. Each adapter
must validate that payload against the explicit manifest references before
qualification. [Example input](examples/checkout-estate.json)

The `tcl-bigip-rest::estate` library validates the manifest and uses the
same planner for offline snapshots and observations refreshed through
`Plan::observe_appliances`. Native refresh currently has qualified
projections for rule source and virtual rule attachments. Unqualified
objects, failed reads and unverified absence stay unknown. Preview output
contains object identities, dependencies and actions. Deployed and desired
configuration values are kept out of the preview output.

On Unix, `DurableJournal::open` opens or resumes a plan using a caller-owned
private directory and a 32-byte key from the caller's secret store. It
runs the `Coordinator` against a qualified backend, encrypts the full
checkpoint, and commits it atomically with claims on the plan's authorities.
Those claims survive a coordinator restart and block overlapping plans
until the active plan completes or finishes rollback. Separate processes
must share the same local database and use stable authority IDs. A native
mutation backend still needs lab qualification. The checked retirement
service re-evaluates incoming references against a fresh complete inventory
and persists intent before submitting a deletion.
[Estate API](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate.rs) ·
[Appliance API](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance.rs)


### Preview from read-only archives

Associate an explicit format and path with a designated writer in the
manifest. Use an input with no explicit observations for objects supplied
by that archive.

```sh
f5-query estate-plan estate.json \
  --archive east-a=ucs:east.ucs \
  --archive west-a=qkview:west.qkview \
  --archive dns-a=scf:dns.scf
```

The Rust entry points are `archive::ArchiveDriver::open` and
`estate::Plan::observe_sources`. Rust callers can mix archives and live
read-only appliance sessions through `estate::ReadSource`. Archive previews include source paths,
SHA-256 digests, parsed member names and a read-only marker. Matching
observations describe the captured file. Missing, duplicate or unsupported
objects and fields remain unknown. A snapshot cannot authorise a write,
restore an object, or supply an absence epoch.

SCF supplies configuration text. UCS supports plain or encrypted gzip-tar
archives. The QKView driver recognises gzip-tar bundles with root
`config/bigip.conf`, `config/bigip_gtm.conf`, or the same names in
`config/partitions/<partition>/`. Other layouts need captured evidence.
Only those configuration members are read into memory. The driver does not
import QKView logs or statistics. The projection supplies iRule source,
virtual destination, pool and ordered rule attachments, directly
addressed LTM pool members, and DNS pool and wide IP record types where
present. Unsupported properties remain unknown.

## Publish an FQDN

The first estate operation is a declarative **Publish Application** plan.
For example, publish `checkout.example.net` as an A record through the
`global-dns` authority. Send HTTPS traffic to the east and west LTM groups.
The east VIP is `192.0.2.10:443` and the west VIP is
`198.51.100.10:443`. Each VIP has an explicitly named backend pool, health
monitor, client TLS profile, placement and route domain. The desired state
also names the existing WAF and firewall policies required on each path.
The operator supplies VIPs and network placement or references already
approved allocations.

```mermaid
flowchart LR
    Client[Client] -->|DNS query| DNS[Wide IP and DNS pool]
    DNS -->|Selected VIP address| Client
    Client -->|HTTPS to selected VIP| East[East LTM virtual]
    Client -->|HTTPS to selected VIP| West[West LTM virtual]
    East --> EastPool[East backend pool]
    West --> WestPool[West backend pool]
```

One plan orders the change from the backend toward the client. A step
depends on the resources it consumes and their readiness checks. Sites with
independent dependencies can prepare in parallel. DNS publication is a
shared barrier across the advertised sites.

| Order | Desired state | Evidence before progressing |
| --- | --- | --- |
| 1. Discover and capture the baseline | Resolve authorities, writers, partitions, placement and existing resources. Record the serving path and ownership of each object. Plan the forward change and its inverse. | Confirm build, permission, object baseline, sync health, address availability and a viable restore path. List conflicts and all touched authorities in the preview. |
| 2. Prepare backend dependencies | Resolve existing origins and prepare BIG-IP monitors, pools, members and required backend-side security. Keep the prior serving resources available. | Verify backend health and reachability from the intended site, then confirm the authority has converged. |
| 3. Prepare the serving path | Prepare downstream gateways before the listeners that use them. Configure LTM virtuals, attach required policies and profiles, and verify each site's path before advertising it. | Read back settings and required policy attachment on the serving path. Verify expected peer convergence, listener reachability and a direct end-to-end probe at each site. |
| 4. Prepare DNS dependencies | Resolve existing datacentres and BIG-IP DNS server objects. Resolve or create server virtual entries supported by the selected discovery mode. Prepare the A pool and its intended members, monitors and selection rules. | Match each DNS server virtual to the intended listener tuple and site. Verify that DNS reports the intended pool members and that they are eligible to answer. Use isolated pools where changing a shared pool would alter a live Wide IP early. |
| 5. Publish and verify | Create or update the A Wide IP and its ordered pools. This step exposes the name or changes its answers. | Read back publication and verify propagation on the relevant members. Check an authoritative DNS response and end-to-end health for each advertised site. |

Prefer staging a separate replacement when changing an in-use object could
cut over traffic before verification. An in-place operation needs a
verified safe transition and inverse. Treat its first serving change as an
activation step. A plan that cannot preserve a viable baseline requires an
explicit maintenance workflow. Origin deployment is a separate concern.
The estate planner consumes origin readiness evidence and applies the
BIG-IP resources that depend on it.

The first slice assumes existing device and DNS groups, an
already delegated DNS zone, existing data centres and DNS server
registrations, and explicit listener and backend placement. Policies,
certificates and profiles are reusable inputs. Supporting policy creation,
trust/bootstrap, zone delegation, IP allocation or extra record families
extends the plan with additional verified steps. Where a policy is required,
a missing attachment or unverifiable security gateway blocks DNS publication.

The preview shows the resolved path across owners, the per-object diff and
the dependency graph. Each step reports planned, already satisfied,
committed, verified, blocked or uncertain. Reuse those results in the
CLI, report and editor. The first implementation slice is an offline
or read-only preview using the same estate model. The first live slice uses
one DNS group, two LTM groups and an A Wide IP, with security references
validated where present.

## Allocate traffic across deployments

Estate models a checked allocation operation on an existing application
entry point. The offline slice plans existing LTM site listeners with
separate downstream deployment pools and exercises changes only with
fixtures. Each allocation names the split point and its authority,
explicit downstream deployment endpoints, scope, traffic unit, selection
policy, desired weights or cohorts, and a restore allocation. Deployment
endpoints identify downstream virtual servers, pools or origin sets
through the estate graph. Multiple serving deployments may share an
upstream FQDN or listener.

| Split point | Traffic unit and qualification |
| --- | --- |
| BIG-IP DNS near the client | Authoritative DNS answer selection across eligible VIPs. TTLs, resolver caching and health filters affect how traffic follows those answers. Verify the native policy and answers by scope. |
| LTM ingress or gateway | Connection or request allocation to deeper virtual servers or deployment pools. Qualify weighting or cohort selection, persistence, fallback and telemetry on the target before use. |
| Downstream listener or pool | Allocation among separate origin sets. Resolve each set to its deployment revision and verify the qualified member or pool selection behaviour. |

The plan checks reachability, health, security attachments, capacity and
restorability for every path that may receive traffic. Prepare and verify
downstream paths before changing the split point. Require a qualified
adapter operation for that mechanism and a scope-specific verification
method. Represent desired weights, acknowledged native configuration,
effective eligibility and measured traffic share separately. Read back the
applied allocation, verify peer convergence, and provide propagation and
traffic observations to the caller.

Journal each scope's last verified and attempted allocation. Independent
authorities can converge at different times. Bound exposure at intermediate
states and hold dependent operations while the result is partial or
uncertain. Restore the previous verified allocation through a checked
serving change. Keep displaced targets available through cache, persistence
and connection drain. The release controller decides whether and when to
request another stage. [Progressive release example](bigip-application-rollouts.md#progressive-rollout)

## Apply, roll forward and roll back

A step supplies its checked object transition to the managed adapter.
The adapter plans local field and relationship operations and qualifies both
directions. The estate graph orders those steps across authorities.
Resolve qualification for each designated writer. An estate can span
builds or drivers, and each step can lower to different native operations.
If a writer changes or is upgraded during recovery, revalidate the
operation and the saved projection on that target before resuming.
[Managed mutation planning](bigip-managed-adapter.md#planning-object-and-relationship-mutations)

The Rust API presents an estate execution as `estate::VirtualTransaction`.
Create one with a plan, a backend and a journal store, then call
`apply(&mut journal)`. The journal carries the transaction's state across
restarts. Call `rollback(&mut journal)` to reverse the plan or resume
compensation. `DurableJournal` provides the same operations with a persistent
checkpoint. Each authority still commits separately. Estate rollback uses
checked compensation, and unresolved publication or drain holds the affected
dependencies.

```rust
use tcl_bigip_rest::estate::{Journal, VirtualTransaction};

let mut journal = Journal::new(&plan);
let mut transaction = VirtualTransaction::new(&plan, &mut backend, &mut store);
let outcome = transaction.apply(&mut journal);
```

Persist a journal per plan and desired-state revision. The caller supplies
authoritative shared storage when coordinator instances run across hosts.
The built-in executor operates in-process. It can issue the same checked
work through caller-supplied dispatch and reconcile the same receipts.
Encrypt the journal at rest, restrict access and protect its backups and
retention like UCS archives. The store serialises recovery of a given plan and holds
coordination rights for its affected authorities. Participating writers
use the same designated device and verify its authority before submitting
a fenced operation.
[Dispatch, ownership and recovery](bigip-orchestration-execution.md#recovery-and-ownership)

Record intent before submitting writes. For each attempted change journal
the authority, designated writer and backend, object, ownership, verified
baseline and expiry, desired state, inverse and a unique attempt ID.
Persist the opaque native handle when available. The verified receipt
ties the attempt to the observed object and its fence. An identical
desired value from a competing writer cannot establish that receipt.
On expiry revalidate before issuing a new attempt. If submission was
possible, reconcile the existing attempt before another mutation or
compensation. Record verified post-state and sync status before allowing
dependent steps. Record **running, not persisted**
separately. Save and manual sync are authority-wide journalled actions.
Preview other pending changes and block if their ownership or scope is
unknown. Require consent before persisting or propagating unrelated
changes. Prefer `save sys config partitions {…}` where qualified.
Manual device-group sync pushes pending changes on the writer and a
different peer's sync can replace them.

Supported LTM transactions commit within one management target.
ASM or Advanced WAF has a separate service and policy IDs and does not
join `/mgmt/tm/transaction`. Capture the asynchronous apply-policy task,
its completion and policy sync. GTM sync is separate from LTM
device-group sync and gets its own convergence check. Across targets, use the
dependency graph and journal to coordinate compensation. The preview
displays the exact order, baseline and expected inverse of each managed
mutation. Borrowed objects can fulfil dependencies without becoming
cleanup or rollback targets.

| Event | Coordinator behaviour |
| --- | --- |
| **Apply or resume** | Refresh the authority and affected objects. Reconcile already completed steps and commit only outstanding changes. A retry of the same desired state issues no new writes after it is satisfied. |
| **Error anywhere** | Halt dependent steps and the publication barrier immediately. Under the default rollback-on-error policy, reconcile in-flight operations and compensate all completed changes that are safe to undo across all affected authorities, including sites where the forward step succeeded. |
| **Lost response or unreachable authority** | Recover from remote receipts and readback. Keep uncertain steps and their dependencies protected. Continue compensation where it is independently safe, and persist the rest as rollback pending. |
| **Roll forward** | An operator can select a corrected desired-state revision. Re-plan from reconciled observed state. Preserve the prior stable serving path until the new plan passes its readiness and publication checks. |
| **Rollback after activation** | Restore or withdraw the client-facing state first. Verify DNS propagation and allow the observed TTL, cache and connection drain. Then undo DNS pool bindings, listeners and security attachments, and finally backend dependencies. Follow reverse dependency order for the actual committed changes. |

A before-image uses a versioned restorable form per resource kind,
strips read-only fields and records completeness. Fetch needed child
collections with qualified `expandSubcollections=true` or read them
explicitly. A pool's reference links alone cannot restore its members.
Preserve existing opaque secrets on updates where possible. If a
password, private key or other write-only field cannot be recovered from
a trusted source, mark the proposed step non-reversible in the preview.

| Resource | Restorable form and completeness |
| --- | --- |
| iRule | Qualified identity and exact source with dependency references. Complete for a source-only update when unchanged metadata stays in place. |
| LTM virtual | Writable listener fields and ordered rule, profile and policy references. Restore only with known dependencies and complete attachment lists. |
| LTM pool | Writable pool fields and an expanded, independently verified member collection. Non-reversible when a member or its required configuration is missing. |
| GTM wide IP and pool | Writable record and pool/server bindings, with qualified DNS ordering and sync semantics. Non-reversible until those restore forms are qualified. |
| ASM or Advanced WAF | Opaque policy identity and versioned policy export with required secrets and attachment state. Non-reversible until import, async apply and sync are qualified. |

Cooperative fencing is the selected model. On the standalone 21.1.0.1 VE,
a duplicate internal data-group fence failed at commit in all five trials.
A later failed command rolled back both the rule mutation and fence creation.
An iRule Manager could commit this fenced rule-source operation. The adapter
must check the queue order, read the fence and object to reconcile an
unanswered commit, and qualify each additional resource kind.
[Transaction fencing](bigip-21-transaction-fencing.md)

The coordinator derives a fence from the identity of an authoritative
resource and its baseline. A managed per-object internal data-group marker
advances in the same transaction as every create and delete. Its generation
identifies the absence epoch. The standalone trial also showed that deleting
an old fence lets a writer reuse the previously rejected baseline. Keep
automatic fence retirement disabled until the coordinator enforces a maximum
baseline age at commit and accounts for issued transactions still in flight.
A transaction can outlive its client. Reconcile unresolved commits before
retiring the fence they may still need. [Absence epoch and retention](bigip-21-transaction-fencing.md)

Appliance mutation paths stay disabled. HA writer changes and sync require
evidence from a failover pair. A standalone result cannot qualify authority
handoff, peer convergence or cleanup after a writer switch.
[Write safety options](bigip-rest-workspace-sync.md#write-safety)

Use the before-image to restore updated objects and verified absence to
identify new objects that can be removed. Before compensation, verify
that the current object still matches the plan's observed post-state and
that its authority supports a safe write. A subsequent edit or divergent
peer blocks that compensation step. Report completed rollback only after
all affected authorities and the restored service path verify. Show
unresolved objects and their remaining operator actions by authority.

For example, if west fails preparation after east is ready, keep the old
Wide IP in service and unwind the new east and west changes that can be
safely reversed. If the health check fails after the Wide IP changes,
restore the old answers and keep the replacement VIPs available until
cached clients have drained. A disconnected west remains pending if its
state cannot be verified.

The 21.1 inventory identifies discovery candidates for device groups
and sync status under `/mgmt/tm/cm`, DNS server objects, A pools and A Wide IPs
under `/mgmt/tm/gtm`, and application and firewall policy resources under
`/mgmt/tm/asm` and `/mgmt/tm/security`. The catalog does not demonstrate
estate apply for those resources. On the tested build, queued iRule
preconditions failed to protect a competing write at commit. Treat
cross-authority apply and its inverse writes as unqualified until each
required operation has its own evidence.
[REST discovery and transaction evidence](bigip-rest-workspace-sync.md#big-ip-211-rest-discovery-evidence)

### Journal operation and recovery

The `estate-journal.redb` file is a local coordinator store on Unix.
Provision a private directory on a local filesystem. Each active process
opens the database exclusively. Replicas must not point separate local
databases at the same authority. The store uses authenticated
encryption for checkpoint contents and commits them with the authority
claims in one durable database transaction. It retains terminal records
by application and revision so future recovery can use the original
plan and evidence. A caller must reuse the exact plan and key to resume.

After a checkpoint failure, close and reopen the database to determine
the last durable state before proceeding. Checkpoint contents can include
deployed rule text and sensitive before-images, so restrict access to
the directory, encryption key and backups. The local format is a
single-host implementation detail. A caller who distributes the work
supplies storage that meets the same checkpoint
and claim contract, and operates encryption, key management, backups
and retention for that storage.
[Journal implementation](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/estate/journal.rs)

## Retire unused objects

The estate coordinator decides when a deployment reaches its rollback
retention boundary and which revisions, in-flight plans and remote references
still protect objects. It retains authority claims while outcomes are
unresolved and supplies baseline expiry and settlement evidence for fence
retirement. It supplies those roots and observation freshness to
the lower-level object lifecycle service. The service owns mark, candidate
reporting and checked sweep for each configuration authority.

- Mark active configuration, shared and borrowed resources, local and
  cross-authority references, retained revisions, and uncertain operations.
  Preserve objects when visibility is partial, a reference is dynamic or
  unresolved, or a peer's state is stale. Treat a missing item from an
  incomplete scan as unknown.
- Show a retirement preview for unmarked, plan-owned objects after their
  grace period, with their owning authority, last known references and the
  reason each object is eligible. Keep old resources through DNS and
  connection drain and the configured rollback retention interval.
- Sweep from dependents to dependencies. Before each deletion, refresh
  ownership, identity, expected revision, and inbound references. Verify
  absence and peer convergence before removing shared dependencies. When
  deletion support or evidence is missing, keep the candidate in the
  cleanup report. Repeating a verified sweep treats an absent object as
  already satisfied.

Reuse the existing BIG-IP graph and cleanup analysis to nominate candidates.
Cross-authority references and lifecycle protection supplied by the estate
are additional inputs to the checked sweep.
[Existing cleanup analysis](https://github.com/bitwisecook/bigip-conf-rs/blob/866280e7071a3abd308df0b1950a4a7eb1e6cace067e4b573cbc51e00a49ec0a/rust/tcl-bigip/src/cleanup.rs) ·
[Object lifecycle boundary](bigip-rest-workspace-sync.md#object-lifecycle)

## Route workers and check a plan

Bind one worker per configuration authority with `estate::Router`. The
binding must match the full authority configuration, including its
designated writer. The router rejects missing or changed bindings.
`VirtualTransaction::check` collects failed reads and operation
qualifications before any write or checkpoint. The transaction repeats
preflight at apply time using the current observations. A failure to
persist a journal transition retains the preceding recovery state.

## Lab acceptance

- Inventory one LTM HA group per site, one DNS sync group and the required
  security provision. Record build, device identity, group membership,
  writer eligibility, sync status, traffic-group owner, partition and
  capability evidence for each scoped operation. Include an active-owner
  change and an out-of-sync peer.
- Capture the native REST methods, resource paths, permissions, conditionals,
  responses and independent readback for monitors, pools, virtuals, reusable
  security attachment, DNS server virtuals, DNS pools and Wide IPs. Exercise
  transaction validation, concurrent mutation and scoped recovery on one
  authority before enabling cross-authority apply.
- Preview a complete deployment, apply it in the lab, verify every advertised
  answer and service path, then repeat against the same desired state. The
  repeat should issue no configuration writes.
- Fail a backend, security or LTM step at either site before publication.
  Verify the old DNS path stays up, all safely reversible changes are undone
  across both sites and a resume performs only outstanding work.
- Fail DNS publication, then fail end-to-end health after successful cutover.
  Verify restored answers, peer convergence and retention of the new path
  until cached answers and active traffic drain.
- Disconnect a writer after commit, restart the coordinator and exercise
  both rollback and a corrected roll-forward revision. Prove the journal
  recovers without replaying an uncertain mutation or deleting its
  dependencies.
- Sweep a retired deployment with an object shared by another application,
  an unresolved reference, a concurrent edit and a peer with stale
  inventory. Only unreferenced, unchanged and owned objects with complete
  evidence should be deleted. Repeat the sweep to verify it is idempotent.
