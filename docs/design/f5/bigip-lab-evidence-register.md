# BIG-IP lab evidence register

This register is the handoff for a separate lab session. Each row describes
the evidence needed to qualify a behaviour. The firmware, build, module
and interface recorded with a result determine where it can be used.
Existing 21.1 transcripts provide starting points. Every open row still
requires its own evidence.

[REST response probes](bigip-irule-profiling-probe.md#rest-response-captures) ·
[Mutation probes](bigip-irule-profiling-probe.md#qualify-object-mutations-in-icontrol-rest-and-tmsh) ·
[Estate acceptance](bigip-estate-operations.md#lab-acceptance)

[Standalone 21.1 lab results and remaining gaps](../../../evidence/bigip/questions/pr-2787/README.md)

[v21 REST endpoint inventory and lab follow-up](https://github.com/bitwisecook/bigip-catalog/blob/main/bindings/bigip/icontrolrest/v21-capture-request.md)

## Start with the shared inputs

| ID | Question or input | Return from the lab |
| --- | --- | --- |
| LAB-01 | What exact platform and interfaces does this result describe? | Record product, TMOS release/build, hardware or VE, installed hotfixes, provisioned modules, relevant device groups, lab clock error and API version. Provide sanitised system/version, local-device identity and provisioning responses. Keep actual credentials and device identifiers out of the committed bundle. |
| LAB-02 | What does each build advertise over iControl REST? | Return the full route inventory with method discovery, owning module, resource/collection/command/stats classification, OPTIONS examples where available, role used, and which rows were exercised. Include raw captures and the inventory-producing command or script. Feature coverage depends on exercised rows. |
| LAB-03 | What does tmsh document for each build? | Supply versioned manpages or help exports with object hierarchy, syntax, properties, value ranges or enums, defaults, typed references, field mutability, collection operators and transaction commands. Prioritise LTM virtuals, pools, nodes, profiles, monitors, rules and data groups, then GTM Wide IP, pools and server virtuals, security and ASM/WAF, device groups, logs and artefact commands. Include the same pages from older builds where practical so changes can become versioned schema rows. |
| LAB-04 | What can least-privilege principals do? | For each operation and inverse return allowed and denied exchanges by role and partition. Include credential classes for service accounts and record how each is scoped without retaining secret values. Exercise transaction begin, enqueue, commit and readback separately from direct writes. Include token login/expiry/revocation, missing or expired authentication and role-denial examples. |

[LAB-01 and LAB-02 follow-up](https://github.com/bitwisecook/bigip-catalog/blob/main/evidence/bigip/questions/pr-2787/v21-rest/README.md)
records authenticated discovery on both guests and the temporary AFM
profile. Build manifests, route TSVs, OPTIONS and resolver responses,
dynamic templates, and restoration receipts are linked from that bundle.
LAB-04 now includes a Guest versus Administrator comparison for resolver
and worker reads. Operator and narrower partition comparisons remain
open. Both devices reported a disconnected peer for LAB-10.

Manpages and route metadata can seed the registry and establish the
candidates for capture. Record the supplied syntax verbatim with its
edition or build. Preserve the observed native request and readback for
every semantics or authority claim that will gate writes.

## Qualify resource writes and transactions

| ID | Question | Return from the lab |
| --- | --- | --- |
| LAB-05 | Which response proves absence, empty, busy, rejection or uncertain delivery? | Capture exact envelopes, raw status and relevant headers, including mcpd not-found, gateway or HTML 404/503, no log results, retry headers, restjavad restart and lost response after a completed local transaction. Show independently verified state after suppressed replies. |
| LAB-06 | What does each projection include or omit? | Compare full REST object reads, explicit field selection with generation, unknown fields, unsupported filters, pagination and expanded subcollections against tmsh readback. Record omitted versus explicit empty versus missing permission. Include selected fields needed to identify writable, required, computed and secret values. |
| LAB-07 | What do add, remove, replace, clear, create, update and delete mean per kind? | Capture before, forward and inverse for ordered rule attachments, default pool references, profile attachments, keyed LTM pool members, data groups, GTM membership and Wide IP associations. Show preserved sibling fields and explicit clear forms. Read through both interfaces and capture one fixture with nested folders, explicit route domain zero, IPv6 and wildcard ports. |
| LAB-08 | Can a resource be renamed safely and how do references change? | For supported native rename or create/retarget/delete, capture dependency conflicts, exact object and reference readbacks, transaction order, failed last command, and restoration. Record any native stable identifier across rename, deletion and recreation. Keep runtime drain and traffic cutover evidence separate. |
| LAB-09 | Can the worker qualify a forward write and its exact inverse? | For each candidate kind prove native transaction boundaries, observed rollback for a later failed command, receipt readback after disconnect, and required roles. Verify fence support, absence epoch, stale baseline rejection, and which writers can bypass cooperative fencing. The 21.1 fenced rule result covers one specific operation. |
| LAB-10 | What happens when the writer changes or synchronises? | Use a paired HA lab. Record designated member and health before and after failover, peer generation/readback, pending config, manual and automatic sync, partition saves, and behaviour of in-flight or uncertain work. Exercise GTM sync separately and the async WAF apply and convergence path where provisioned. |
| LAB-11 | Which native allocation can move and drain real traffic? | Capture the exact LTM or DNS split primitive, counting unit, ratio/weight limits, readback, failure and inverse. With matched origin and client observations show 100/0, partial, 0/100, stale DNS caches, persistence, pre-existing connections and post-change drain. Record scope and role, including any overlapping split points. |

## Qualify diagnostics and editor features

| ID | Question | Return from the lab |
| --- | --- | --- |
| LAB-12 | Which archive jobs and layouts can be supported? | Capture SCF, UCS and QKView creation or discovery, sync/async acknowledgement, completion, stream range requests and replies, a file larger than 1 MiB, and deletion of a probe-owned artefact. Provide sanitised member listings and small synthetic archive samples, including TMOS metadata, partition configs and optional statistics/log sections. Record minimum roles and absent or encrypted variants. |
| LAB-13 | Can PCAP run through a bounded, qualified BIG-IP API? | Capture start, filter/interface scope, time and size limit, cancellation, status, retrieval and cleanup with the minimum qualified role. Supply redacted packet metadata on both legs with client/origin ground truth and clock offset/uncertainty. |
| LAB-14 | What do native stats and certificate data actually measure? | Capture virtual, pool, member and DNS stats across matched samples and resets. Include field names, units, counter widths, clock, dimensions and unavailable fields. For expiry checks collect certificate metadata, chain/profile attachments and full/truncated scope, with synthetic or public certificates. |
| LAB-15 | Can the editor retrieve bytecode and exact source attribution through supported APIs? | Capture the same deployed source digest and complete disassembly, opcode metadata, literals and source map via the intended role. Include 21.1 controls and a deliberate edit between snapshots. Show trace records, ordering, omissions, truncation and correlation independently of extraction through privileged lab controls. |
| LAB-16 | Can the editor manage a profiler and obtain real durations? | Capture create/start/expiry/stop/recover/delete, per-device and per-TMM behaviour, lost response and role split. Supply legacy timing counter samples and a paired timing source for a real timeline. Existing profiler emission timestamps establish ordering evidence and cannot supply frame durations. |

## Evidence bundle and acceptance

For each result include the row ID, build and role, prerequisite
configuration, exact operation sequence, relevant response headers,
sanitised request/response bodies or stdout/stderr and exit status,
preconditions, observed readback, and an explanation of what the evidence
establishes. Separate documented, advertised, observed, denied and
unavailable outcomes. Record probe ownership, pre-existence checks,
cleanup and verified removal, including any artefacts. Preserve
failures and partial results. A failed operation is useful evidence when
its delivery and subsequent state are known.

Run the standalone read and fixture probes first. Reserve multi-device
failover, sync and traffic tests for the paired lab. Keep each write or
capture scoped to disposable lab objects and synthetic traffic under the
existing lab cleanup contract. The repository keeps live writes disabled
until the relevant operations, inverse, permissions and recovery have
been qualified.

## Additional driver inputs

- LAB-02 and LAB-03 also need the legacy iControl service definitions or
  WSDLs for supported builds if that driver is in scope. Capture native
  operation names, resource identifiers, response envelopes and session
  authentication. Record which REST, tmsh and iControl operations share
  transaction boundaries and which run separately.
- LAB-04 and LAB-09 need principal-specific results for both directions
  of each checked operation. Include read-only credentials that can
  inspect the object but cannot qualify the inverse.
- LAB-11 and LAB-14 need observations that can qualify a release gate.
  Include the serving scope, deployment identity, collection window,
  counting unit, synchronisation uncertainty and minimum usable sample.
  Rehearse a failed stage and distinguish routing readback from traffic
  observed at the origin.

- LAB-06 and LAB-07 need explicit pool and pool-member monitor expressions
  from REST and tmsh. Include omitted values, inherited and disabled
  states, single monitors, all-of, quorum, nested folders, member
  overrides, custom monitor parameters and rejected expressions. Capture
  how short names resolve when the same monitor name exists in the pool
  folder, its partition root and `/Common`. Record
  the before-image and exact inverse for each qualified mutation.
- LAB-13 and LAB-14 need connection table samples for IPv4, IPv6, explicit
  route domains and a client handshake with no backend connection. Capture
  filter support, placeholders, difference from tmsh and paired packet
  counts for the direction associated with each native counter.

- For LAB-03, capture the same read through the SSH exec channel and
  iControl REST Bash utility. Include stock and restricted shells,
  stdout and stderr, command status, administrator and minimal roles,
  absolute paths in nested folders, object missing or access denied,
  omitted fields and truncated responses. Confirm how the REST utility
  passes command arguments, returns diagnostics and handles long output.
  Include paired `show sys connection` outputs for the same observations
  in LAB-13 and LAB-14.
