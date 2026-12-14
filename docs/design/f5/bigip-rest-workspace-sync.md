# Shared BIG-IP REST workspace sync

## One appliance integration

Native CLI, report collection, profiling and editor sync share the
BIG-IP integration. They call the managed adapter for one-device work
and the estate coordinator for rollout across configuration authorities.
The LSP analyses source documents and the editor invokes native operations
through the local CLI. Reuse the existing configuration and archive
libraries. Reports and their WASM renderer can consume local inputs and
normalised snapshots.

| Layer | Owns |
| --- | --- |
| 1. iControl REST client | One-to-one native endpoints, payloads, response headers and delivery. [Wire contract](bigip-rest-response-contract.md#layers) |
| 2. Managed appliance adapter | Backend selection and capabilities, consistent objects and errors, CRUD, commands, statistics, transactions, capture, artefacts and checked per-authority lifecycle. [Managed contract](bigip-managed-adapter.md) |
| 3. Estate coordinator | Topology, plans, authority ownership, readiness and convergence, journal, checked changes, compensation and retirement policy. [Estate contract](bigip-estate-operations.md) |

The specialised application layer sits above these infrastructure
interfaces and uses estate allocation and lifecycle operations to run
blue/green and progressive releases. The default executor runs in-process.
Host applications can supply dispatch and storage adapters to distribute
work across processes or regions.
[Application rollouts](bigip-application-rollouts.md) ·
[Orchestration execution](bigip-orchestration-execution.md)

Dependencies run from estate to managed adapter to driver. iControl REST
is the initial driver. Qualified iControl SOAP or tmsh drivers can sit
alongside it. Consumers share the managed contract and can restrict
accepted drivers. The current implementation spans the REST, managed and
estate modules of one crate.
[Current crate](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/lib.rs) ·
[Profiler workflow](bigip-irule-profiler-v1.md)

| Shared operation | Consumers |
| --- | --- |
| Connection, object identity, capability and error handling | CLI, report collector, profiler and editor |
| Rule and virtual inventory, ordered attachments, exact source snapshot | CLI object queries, report context, profiler rule picker and live editor |
| Source update and post-write readback | CLI object tools and live editor |
| Artefact job lifecycle, download and provenance | CLI fetch, report collector and editor snapshots |
| Structured API errors and scoped LTM log reads | CLI, editor diagnostics and profiler retrieval |
| Statistics, bounded profiler captures and recovery | CLI and profiler views, with optional report input |

Share device identity, full partitioned object paths, source digests and
capture timestamps across results. Avoid credentials in results or renderer
inputs. The supported target matrix records capabilities per operation,
build and identity. The probe's least-role findings apply to the tested
all-partition identities. [BIG-IP 21.1 REST role evidence](bigip-21-rest-api-roles.md)

## Object lifecycle

The managed adapter owns mark, retirement preview and checked sweep for
each authority. Use the existing configuration
graph and cleanup analysis to identify local candidates. Accept protected
roots, cross-authority incoming references and observation completeness
from the caller. The estate layer supplies active and retained revisions,
rollback holds and traffic-drain evidence. The lifecycle layer owns
revalidation, dependency-ordered deletion and verified absence for an
individual configuration authority. The REST transport just supplies the
verified calls. [Estate retirement and cleanup](bigip-estate-operations.md#retire-unused-objects)

## BIG-IP 21.1 REST discovery evidence

The 8 December 2026 standalone lab on 21.1.0.1 build 0.0.26 collected
1,942 advertised routes. Its TSV has 2,108 rows after including documented
and observed templates and schema-derived candidates. The three top-level
indexes were retrieved by authenticated GET. Preserve the provenance of each
path and method. Route advertisement, a successful OPTIONS response and a
shipped CLI schema binding are separate observations. None proves the
permissions, JSON fields, side effects or write guarantees of a specific
operation on a given device. For example, OPTIONS on `/mgmt/tm/transaction`
returned 403 or 429 while the explicit transaction POST succeeded.

The preserved 12 December resolver sets contain 1,876 unique advertised
paths. The earlier 1,942-route count is 66 higher. The earlier path set
remains unavailable, so the difference has no verified per-route
attribution. [Resolver provenance, build manifests and dynamic evidence](https://github.com/bitwisecook/bigip-catalog/blob/main/evidence/bigip/questions/pr-2787/v21-rest/README.md)

Discover from the configured management origin. Read both `items[].link`
and `items[].reference.link` where the index provides them. Keep route and
pagination links pinned to the same appliance, extracting path and query
from a verified link. Handle the appliance's `https://localhost` self-links
using the established management origin. Refuse unrecognised authorities
and preserve opaque resource identities. Treat pagination as an
endpoint capability. An OPTIONS 429, empty Allow value or schema-only row
leaves method support undetermined. Use bounded, targeted probes.
[F5 iControl REST reference](https://clouddocs.f5.com/api/icontrol-rest/)

The route index registers `/mgmt/tm/cm/device`,
`/mgmt/tm/cm/device-group` and `/mgmt/tm/cm/sync-status`. Their successful
OPTIONS samples advertised GET. It also registers
`/mgmt/tm/gtm/wideip/a`, `/mgmt/tm/gtm/pool/a` and
`/mgmt/tm/security/firewall/policy`; their OPTIONS samples did not
establish supported methods. `/mgmt/tm/sys/config` advertised POST
without a tested SCF save, and `/mgmt/tm/util/qkview` was registered
with only rate-limited OPTIONS evidence. A native SCF or QKView job
still needs operation-level proof through download and cleanup.

### Transaction evidence on 21.1.0.1

The control created a transaction with an empty JSON object, queued an iRule
source PATCH and a disabled virtual's description PATCH, and submitted
`VALIDATING` without a coordination header. Direct GETs showed the baseline
until submission and both queued values afterward. Submit and terminal
readback returned `COMPLETED`.

In two competing-write runs the result was also `COMPLETED`. One queued
iRule PATCH carried a stale JSON `generation`; the other carried a
deliberately nonmatching `If-Match` header. Both overwrote the competing
iRule edit and updated the virtual description. Neither baseline resource
GET returned an ETag. The test exercised preconditions on the queued iRule
PATCH. Direct conditional writes and preconditions on other resource types
still need separate evidence. A later standalone run confirmed atomic rollback
after a failing fenced command. [Transaction fencing](bigip-21-transaction-fencing.md)

Keep guarded live edits disabled on this build. A generation observed in
readback is useful for detecting changes visible before submission. It
provides no commit-time protection in the tested workflow. The protocol
adapter can still inspect and submit transactions for separately qualified
operations. [F5 transaction protocol](https://clouddocs.f5.com/training/community/automation/html/class01/module1/lab6.html)

## Populate and refresh rules

Select `$select=name,partition,fullPath,generation` for rule inventory and
load a body only when the user or a workflow opens it. Capture the response
to an unknown selected field and to an unsupported `$filter` clause before
**Refresh Rules** relies on projection or filtering. Use REST collections when the
target's pagination and partition behaviour have been verified. Fetch
selected rule bodies from `apiAnonymous` and use the virtual's ordered
`rules` array for attachments. Direct object reads are verified on
21.1.0.1 and remain usable with a supplied full path if collection reads
are unavailable. Cache results per management identity and partition.
Keep fresh inventory available while a snapshot job runs independently.

Offer **Refresh Rules** on connect and on demand. A healthy, complete
refresh can replace the previous inventory for the same scope. If the
refresh is partial, denied or disconnected, retain the prior entries and
mark the affected scope stale. Do not infer object deletion from a
partial listing or alter a dirty editor buffer. Open remote copies with
device and object provenance so two rules with the same short name can
be edited independently.

## Collect SCF, UCS, QKView and packet captures

The ordinary rule picker uses REST inventory. Snapshots can populate
browseable rule sources and provide context for reporting and offline
review. A future scheduled collector can call the same named acquisition
workflow, with configured intervals and retention. Keep archive jobs
independent from routine inventory and log polling.

| Format | Appliance acquisition | Local interpretation |
| --- | --- | --- |
| SCF | The REST fetch workflow derives SCF from a downloaded UCS. Direct native SCF save, download and removal remain capabilities to probe. | `tcl-bigip-io` reads SCF and assembles it from UCS members. The shared BIG-IP model parses rules, virtuals and other configuration objects. Preserve whether the SCF was downloaded directly or derived. |
| UCS | The REST client sends the native save and range requests. The managed adapter coordinates the named job and can resume retrieval by name. | The UCS reader in `tcl-bigip-io` extracts and orders config members, including handling encrypted local archives. Archive output and passphrase handling remain outside REST. |
| QKView | Qualify the target's native generate, status, download and removal operations independently. The 21.1 catalog registers `/mgmt/tm/util/qkview`. F5's Python client also identifies that endpoint. | The read-only driver imports recognised gzip-tar configuration members. Qualify additional layouts and redaction with captured fixtures. Missing objects and unsupported fields remain unknown. |
| PCAP/PCAPNG | A future verified capture API owns start, stop and download on the appliance. The 21.1 evidence establishes connection-table reads and a root-shell packet path. The packet path falls outside the native API requirement. | The existing BIG-IP packet code owns decoding, F5 flow metadata, enrichment and trace correlation. Feed imported captures through that path. The profiler consumes packet observations with clock, direction and capture-point provenance. |

The REST client carries native requests, raw reply bytes and range
headers. The managed adapter owns acquisition policy, verifies completion
and streams to a caller-supplied writer. The CLI or native collector owns cache and output files,
snapshot provenance, conversion and handoff to reports or the editor.
This keeps the report and its WASM renderer usable with local inputs.
[Current UCS acquisition](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/appliance/artefacts.rs) ·
[Archive reader](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-io/src/ucs.rs) ·
[Packet enrichment](https://github.com/bitwisecook/bigip-conf-rs/tree/HEAD/rust/tcl-bigip/src/pcap_enrich.rs) ·
[Flow model](https://github.com/bitwisecook/bigip-conf-rs/tree/HEAD/rust/tcl-bigip/src/flow/mod.rs)

Named UCS retrieval uses
`GET /mgmt/shared/file-transfer/ucs-downloads/{name}.ucs`. The adapter
discovers the length using `Content-Range: 0-0/0`, verifies each subsequent
range and total, and streams chunks of at most 1 MiB within the caller's
size budget. Confirm this exact exchange against the 21.1 UCS endpoint.
The collection workflow models one synchronous `POST /mgmt/tm/sys/ucs`
and goes straight to retrieval after acknowledgement. Any unverified 404
ends retrieval. Preserve the name and phase to resume a download without
repeating the save. Live REST saves remain disabled. Capture the save
response at large sizes and whether `/mgmt/tm/task/sys/ucs` exists and
returns `_taskId` and `_taskState`. Capture the native delete operation
and verified absence for a job-owned archive before enabling cleanup.
[F5 UCS resource](https://clouddocs.f5.com/api/icontrol-rest/APIRef_tm_sys_ucs.html) ·
[F5 file transfer protocol](https://community.f5.com/t/demystifying-icontrol-rest-part-5-transferring-files/67977) ·
[F5 QKView client](https://github.com/F5Networks/f5-common-python/blob/development/f5/bigip/tm/util/qkview.py)

Save provenance with each completed snapshot, including device, build,
artefact kind, collection time, configuration digest and source coverage.
Keep archive-derived source browseable after disconnect. Bind it to a
fresh direct REST read before editing live. Limit cleanup to job-owned
objects. Verify the appliance retention or cleanup path before enabling
scheduled collection. UCS can contain private keys, QKView can contain
operational logs, and PCAP can carry client payloads. Retain raw files
only when requested, in a user-private location outside the workspace
and report bundle.

## Save to BIG-IP

Use **Save to BIG-IP** for one existing rule. An editor may also offer an
explicit live-save mode for a document bound to a specific appliance and
full rule path. In that mode a deliberate Save requests the same operation.
Autosave continues to write only the local buffer. Show the target, source
diff and running-configuration effect before enabling live-save for the
document. A rule update can affect attached traffic as soon as the appliance
accepts it. Persisting the appliance configuration and synchronising peers
are distinct operations.

1. Bind the editor to a baseline source digest and the device revision
   reported by a direct rule GET. Run local diagnostics and let the
   appliance decide whether the source is accepted. Serialize saves for
   each rule and keep the sent editor revision with each request.
2. Re-read the targeted object. If the deployed source or relevant
   generation has changed, show a three-way comparison and retain the
   unsent edits. If the object disappeared, leave the document detached.
3. Use a verified source-only update of the existing rule resource. Probe
   `PATCH` with `apiAnonymous` and conditional-write behaviour on the
   target. Reuse the CLI's PUT path only if the target preserves unrelated
   fields and supports the same verified stale-write protection. A
   read-before-write check alone cannot close the race with another editor.
   Enable live-write mode only once that protection is established.
4. Re-fetch after a successful response. Mark the sent revision as
   deployed only after the device source matches under the documented
   normalisation, if any. Later edits stay dirty. A timeout after submit
   is an uncertain write until the device can be read again. Keep the
   original source available for comparison and explicit redeployment.

Deployments invalidate cached attachment context where relevant and close
the profiler's current stats baseline for the updated rule. A capture's
stored source remains immutable. Associate later samples with the newly
verified revision. Attachment editing and rule creation remain separate
operations. [Current CLI write path](https://github.com/bitwisecook/f5q-rs/blob/e420c0309ccea88e27306dd19c5f026763c28aa188151491630d5ab72f764f6e/rust/f5-cli/src/commands/remote/object_io.rs)

### Write safety

The observed 21.1 transactions honoured neither `If-Match` nor
`generation` at commit. A completed transaction followed by a different
readback is `Superseded`. Treat it as a lost-update signal and retain the
observed state for reconciliation. Cooperative fencing is the selected
approach. The standalone iRule transaction is qualified in the lab.
Live source saves, compensation and checked sweep stay disabled while
the native adapter and baseline retention protocol are pending. HA
writer change and sync require a failover pair.
[Transaction fencing](bigip-21-transaction-fencing.md)

| Option | Protection and qualification |
| --- | --- |
| Cooperative fencing | Create a unique fence for the baseline in the same transaction. Standalone probes qualified an internal data-group fence and a rule-source change for iRule Manager. Duplicate creates failed and a later command failure rolled back the fence and the rule change. GUI and tmsh changes can still race. |
| Lease per configuration authority | Coordinate on the designated writer. Acquire and renew one authority lease per coordinator operation and stop on loss. Administrators using other interfaces may still change the same object. |
| Explicit detect-only mode | Obtain consent to the race, recheck before submission, compare readback and show superseded or uncertain outcomes. Never silently overwrite or compensate after a conflicting readback. |

Cooperating writers derive the same fence name from the authority, object
identity and verified baseline revision. The application owner, intended
payload and writer process are excluded so competing operations collide.
Queue creation before the mutation, commit both together and retain the
fence while that baseline remains usable. Verified absence can prove
readback. The probed absence epoch comes from the generation of a lifecycle
marker updated atomically on creation and deletion. Fence retirement needs
a coordinator-enforced baseline lifetime and reconciliation of in-flight
commits. External GUI and tmsh writers remain outside the fence.
[Retention and recovery](bigip-estate-operations.md)

### Device identity and certificate pinning

Read `sys/version` and the local member's machine ID or base MAC from
`cm/device` during enrollment. Check the exact response and least role in
the lab. Stamp the device and build onto snapshots. Keep `ver` from
self-links as version evidence and use the management origin for any
subsequent requests derived from links.

A VIPRION cluster IP or a changed DNS answer can route a reconnect to
another peer. ureq 3.6 does not expose a custom certificate verifier.
Its specific root certificates still require hostname verification, and
the default BIG-IP certificate uses `localhost.localdomain`. The CLI
defaults to `--insecure true` with Basic auth. At enrollment, the
operator could verify each device's public-key fingerprint out of band,
then use a custom ureq connector that checks the key at every TLS
handshake, or select a client with a verifier hook and enforce the same
per-device pinning and rotation policy. Managed device-specific
certificates with matching DNS names can instead use normal hostname and
CA validation. The certificate approach is pending the user's choice.

## Show compile errors and runtime logs

The save command returns structured HTTP errors with operation, status,
appliance error code, rule identity and source digest. Display compile-time
errors immediately. Convert a device line or column to an editor diagnostic
only after verifying its coordinate basis for that payload and confirming it
matches the submitted source revision. Put other responses in the
**BIG-IP Output** panel. Local LSP diagnostics retain their own source label
and life cycle.

Use the shared LTM log client for a **Recent iRule Errors** view. The target
probe verified retrieval through
`GET /mgmt/tm/sys/log/ltm/stats?options=range,{UTC-Z}`. Poll only while
the user is watching, with an overlapping bounded time window. Deduplicate
overlap while preserving genuinely repeated messages. Attribute a result to
a rule or virtual only when the record identifies it unambiguously.
Display time, severity and scope from the appliance. Make a source location
clickable only when both source revision and location are supported by
the record. Entries without that evidence remain selectable in the log.
Treat runtime log permissions independently from write permissions.
[Verified LTM log query and roles](bigip-21-rest-api-roles.md#step-3-bounded-profiler-capture)

## Acceptance evidence

- Verify paginated inventory, partition filtering, duplicate short names,
  direct fetch and preservation of dirty buffers. Compare rules and ordered
  attachments from REST against a snapshot of the same appliance.
- Verify each artefact format's native create, progress, download, permission
  and cleanup paths independently. Test incomplete transfers, reconnect,
  oversized or encrypted archives, redacted QKViews, and stale jobs. Confirm
  that a failed snapshot leaves prior inputs usable for the report and editor.
- Verify source-only edit and readback, accepted and rejected compile cases,
  minimum privileges for direct rule-source PATCH and transaction begin, enqueue and commit, stale preconditions with two writers and
  rejected or timed-out writes. Verify that no unrelated object fields
  change and that source persistence is reported separately.
- Produce attributable and ambiguous runtime errors, then verify REST log
  results for each supported role. Test bounded polling, duplicate lines,
  missing log access and a source edit between capture and diagnostic
  navigation.
- Run the same connection and response fixtures through CLI, report
  collection, profiler and live edit operations. Compare identity,
  source digests, error classes and snapshot IDs.

The roles run measured a direct virtual attachment PATCH. The follow-up
fencing run measured begin, enqueue, commit and discard with the protected
rule-source PATCH. IRule Manager was the lowest tested role that committed
the fenced rule-source operation on the standalone lab build. Direct
rule-source PATCH and additional combinations of objects remain separate
qualification cases. The 1,942-route discovery TSV is still pending.
The [adapter route catalogue](https://github.com/bitwisecook/bigip-control-rs/blob/main/rust/tcl-bigip-rest/data/v21-routes.json)
records the separate 12 December inventory and its provenance.
[Roles transcript](bigip-21-rest-api-roles.md) · [Fencing transcript](bigip-21-transaction-fencing.md)
