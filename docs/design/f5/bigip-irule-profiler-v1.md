# BIG-IP iRule Profiler v1

## Release scope

V1 uses native iControl REST for all appliance operations. The verified target
is BIG-IP VE 21.1.0.1 build 0.0.26. Other builds need their own compatibility
evidence before enabling managed capture. Timing and capture are independent
capabilities. The feature includes an observe-only timing dashboard, managed
captures of an already attached rule, and interactive replay after stop.
Capture creates a temporary profiler object and leaves the rule, attachment
order, counters and saved configuration alone. [REST API role evidence](bigip-21-rest-api-roles.md) · [Lab probe runbook](bigip-irule-profiling-probe.md)

| Surface | V1 behaviour |
| --- | --- |
| Device and rule picker | Choose a saved connection, virtual and attached rule. Display the ordered attachments and open an immutable copy of the deployed source. |
| Timing | Show appliance-reported per-event invocation counts, min/average/max cycles, aborts and failures. Show interval deltas for verified cumulative fields. |
| Capture | Choose events and a short duration. Use a temporary profiler and the existing local-syslog publisher. Fetch records after stop. |
| Replay | Filter by event, TMM and flow. Step through a sequence diagram and occurrence table. Offer a count-weighted flamegraph of observed execution paths. |
| Source | Jump to the captured handler when the match is unambiguous. Present observed opcode and command counts beside the handler. |
| Connections | Show observed client and server leg tuples, TMM and packet/byte counts in a connection details view. Treat observations as snapshots of active connections. |
| Export | Save or reopen a versioned v1 JSON session. Export a filtered sequence as Mermaid or complete, count-weighted stacks as folded text. Label the weight unit in the export UI and file name. |

Live streaming, packet-timed ladders, Stevens charts, verified source-line costs,
request latency percentiles and wait attribution
require additional telemetry. Those views remain design concepts. Source
deployment and attachment mutation belong to a separate workflow. The role
probe verified list replacement and restoration, and concurrent-write
protection remains open. [PERF-3 instruction and delivery evidence](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)

## Use the read-only profiler

Run `f5-query profile timing /Common/example --host bigip.example.net`
for one cumulative sample. Add `--samples 12` to poll every five seconds.
A series verifies the responding appliance before and after each sample.
`profile connections 443` reads connection tuples for the client-side
listener port, with packet and byte counters. It does not report
request or response latency.

Use `f5-query profile replay --file capture.txt --virtual-path /Common/vs
--rule /Common/example --event HTTP_REQUEST` for a completed capture.
Raw files are oldest first by default. Pass `--newest-first` for a saved
LTM log snapshot, or replace `--file` with `--since` and an absolute UTC
timestamp to read existing records from a device. Each reply is a
schema-versioned JSON line. Replay reports opaque raw time fields, counts
from reconstructable groups, and incomplete or unattributed records.

In desktop VS Code run **Open BIG-IP Profiler**. The panel uses a build of
`f5-query` with the `profile` command on PATH. It reads CLI credentials
through the existing host-side credential resolver, displays timing trends,
a client–BIG-IP–backend connection diagram, VM command and opcode flame graphs, and event-scoped sequence replay.
When a saved source file exactly matches the deployed revision, VS Code
can annotate unique event symbols with execution count and average cycles.
The overlay clears on local edits or when the source or revision no longer
matches. Managed capture creation, resets, packet latency and per-line
costs remain gated by the evidence described below.
[REST observations](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/profile.rs) ·
[Profiler panel](../../../editors/vscode/src/bigipProfiler.ts)

![Opcode counts and a nested event sequence in the BIG-IP Profiler](images/bigip-profiler-replay.png)

![Directional counters for a client and its backend connection](images/bigip-profiler-connections.png)

### Attribute a saved trace to handler bytecode

In **Open trace**, choose **Replay with deployed bytecode** and select the
bytecode record captured for the same deployed handler. The replay displays
handler-relative instruction counts, conditional branch PCs, target PCs
and exact-path coverage. Branch shares use the evaluations in the
reconstructed paths. Ambiguous, unmatched and incomplete events are
counted separately. Select **Open captured handler** to see inline instruction
counts in a read-only Tcl document. The CLI accepts the same record as `--bytecode FILE`
alongside `--file`.

This importer uses the 21.1.0.1 build 0.0.26 opcode table. It records a
digest of the embedded handler body and expects the operator to pair
it with the matching capture. Automatic acquisition and verification
against an open source document still require a REST provenance path.
The trace provides execution counts and order. Event timing and
instrumented regions provide duration. [Source attribution lab evidence](bigip-21-source-costs.md)

![Handler-line counts and branch shares in the BIG-IP Profiler](images/bigip-profiler-attribution.png)

### Disassemble bytecode and navigate to source

Select **Open bytecode** to disassemble a deployed handler without a trace, or
expand **Disassembly** in an attributed replay to include execution counts.
Each row shows the bytecode offset, mnemonic, typed operands, captured literal
index where applicable, and any explicit branch successors. A branch target
moves focus to its instruction. Select a mapped mnemonic to open the read-only
captured Tcl handler and select the command's source range.

The command map supplies half-open UTF-8 byte ranges relative to the captured
handler. An instruction uses the smallest covering bytecode command range,
with the narrower source range breaking ties. Where the capture supplies no
range, the source cell is empty. The selection uses the captured handler,
including its line breaks and Unicode characters. It can cover a whole
multi-line command when that is the most specific mapping in the bytecode.

Select **Link source file** to direct opcode clicks to an editable local file
containing one exact copy of the captured handler. The profiler tracks text
edits before and within each linked range while the file is open. If a range
is deleted, replaced wholesale, or crossed by a larger replacement, its
opcode link opens the original capture. The disassembly and counts describe
the captured revision throughout the session.

Select text in the captured handler or linked file to highlight all opcode
rows whose mapped ranges overlap the selection. A caret highlights the
ranges that contain it. Linked ranges that still map to edited text show
**Edited**. Deleted or invalidated ranges show **Range lost** and are
excluded from selection in the linked file.

Open **Control-flow graph** for the Tcl-style instruction listing. Each jump
shows its signed displacement and absolute target PC. Click the target to
move to its instruction, or click an opcode to open its mapped Tcl range.
The Compiler Explorer's routing and arrows connect instruction rows using
edges recovered from the deployed bytecode. Replay labels each observed
branch arrow with its percentage
of exact-path evaluations, including zero when the other arm was observed.
Missing branch observations have no percentage. Edits in a mapped branch
range are marked against the captured percentages.

Use `f5-query profile disassemble HANDLER.jsonl` for the same listing as a
schema-versioned JSON message. The listing includes instructions from untaken
paths and instructions with known encodings that replay cannot follow. Counts
in a replay come from uniquely reconstructed paths. Unknown instruction
encodings make a listing fail because the next bytecode offset cannot be
established.

![Source selection highlights mapped opcodes and labels edited or lost ranges](images/bigip-profiler-source-selection.png)

![Control-flow graph with observed branch percentages](images/bigip-profiler-control-flow.png)

![Disassembly with typed operands, branch targets and source links](images/bigip-profiler-disassembly.png)

## Editor workflow

1. Open **iRule Profiler**, choose a device and virtual, then select an
   attached rule. Fetch the deployed source and open it beside **Timing**.
   Use REST collection discovery where validated and allow a full virtual
   path as direct input. The role probe established direct-object reads.
   Poll timing every five seconds while that view is active, with one request
   in flight. Pause on disconnect or when the view is hidden.
2. Open **Capture**, select at least one handler event, preview the target,
   duration and available permissions, then start. Use a five-second default
   and a 30-second v1 maximum. Start with event, rule, rule-VM, command-VM and
   native command occurrences. Bytecode and variable writes are separate
   options because they increase record volume and may contain runtime data.
   Drive the traffic independently. The capture view shows elapsed client
   time and the last acknowledged API operation.
3. Stop early or wait for the client deadline. Collect the results after
   stop and show the capture and cleanup outcomes separately. The result
   view links the sequence diagram, record table, count-weighted flamegraph
   and source through stable occurrence, frame and handler identifiers.
4. Open **Connections** independently of capture. A filtered query can
   still return multiple virtuals. Match the selected listener and partition
   when the response identifies them and label ambiguous candidates. A
   unique, scope-checked tuple match can suggest a trace connection. An
   active connection row does not establish a request or stream identity.
   Select an observed connection to see both tuples and their cumulative
   directional byte and packet counters. The diagram has no time axis.
   [Connection response](bigip-21-rest-api-roles.md#step-4-network-observations)

Use text for device names and generic icons for network roles. Give empty,
permission-denied, unavailable, partial and reconnect states their own
messages. In replay, select an event occurrence to step through its frame entries
and exits and individual recorded opcodes. The sequence follows the declared
file direction and nested frame relationships
and marks missing exits. Input line numbers refer to the capture file. An
elapsed-time axis would imply a clock guarantee the input does not carry.

## REST adapter and privileges

Use certificate-verified HTTPS and the configured management port. Anchor
requests to the explicit management origin and construct paths with the
existing encoded-object identity rules. Treat appliance self-links as data.
The existing transport can reuse Basic authentication. Credentials can come
from the extension secret store or an existing CLI connection profile. Keep
them out of command-line arguments, profiler bundles and webview messages.
A read-only connection stays usable when capture operations are denied.

| Operation | Verified REST request | Lowest tested role |
| --- | --- | --- |
| Check target | GET /mgmt/tm/sys/version | Guest or higher with a working login |
| Read rule and attachments | GET /mgmt/tm/ltm/rule/{id}, GET /mgmt/tm/ltm/virtual/{id}?$select=rules,fullPath | Guest |
| Poll event stats | GET /mgmt/tm/ltm/rule/{id}/stats | Guest |
| Check or create profiler | GET /mgmt/tm/ltm/rule-profiler/{id}, POST /mgmt/tm/ltm/rule-profiler | Manager for create |
| Start or stop | POST /mgmt/tm/ltm/rule-profiler with command and fully qualified name | iRule Manager for an existing profiler |
| Collect local-syslog records | GET /mgmt/tm/sys/log/ltm/stats?options=range,{UTC-Z} | iRule Manager, Auditor or Log Manager among the lower tested roles |
| Delete owned profiler | DELETE /mgmt/tm/ltm/rule-profiler/{id} | Manager |
| Inspect active flows | GET /mgmt/tm/sys/connection with the verified client-side listener port filter and all-properties | Guest |

An all-in-one managed capture connection needs Resource Administrator on the
tested build. A v1 connection profile can instead specify a Manager for
capture control and a separate Auditor or Log Manager for log reads. A
pre-provisioned profiler would need a separate ownership workflow. V1 manages
its own objects. The role table is evidence from all-partition lab identities.
The adapter classifies operations using the actual responses, including
denials returned as HTTP 400 or 401. A successful configuration GET proves
configuration access. The profiler stats endpoint returned 403, and the
configuration state is not runtime status. [REST role and lifecycle evidence](bigip-21-rest-api-roles.md#step-3-bounded-profiler-capture)

Create sends `name`, `partition`, `vsFilter`, `ruleFilter`, `eventFilter`,
`occMask`, `period`, `publisher` and `state`. Use milliseconds for
`period` and `enabled` for `state`. Use `/Common/local-syslog-publisher` on
the verified target. Start and stop send `command` and the fully qualified
profiler `name` to the collection. If the publisher or API capability is
unavailable, keep timing and connections usable.

## Capture lifecycle and recovery

The capture controller runs outside the webview and keeps a small local,
atomic recovery record. It stores the device identity, unique profiler name,
intended scope, object configuration fingerprint, source digest, selected
roles by profile reference, and last acknowledged transition. It records
intent before mutating calls. It keeps one managed capture per appliance
within the local profile store to limit overlap between windows. Another
client or administrator can still act on the same appliance.

| Transition | Behaviour |
| --- | --- |
| Prepare | Confirm the rule is currently attached, snapshot its exact source, confirm the selected event set, obtain a pre-start log baseline if available, and verify the unique profiler name is free. Use the shared adapter’s `Empty` reading for an empty baseline. Other log read errors block start. |
| Create and start | Create with an explicit virtual, rule and event filter, occurrence mask, preset local-syslog publisher and positive period. Read back the effective configuration, including the period, before start. Record successful start as an acknowledgement. A timeout after a write becomes an uncertain operation and is reconciled before retrying. |
| Stop and collect | Request stop on early stop or the local deadline. After acknowledgement, retry empty post-stop reads within a bounded collection window to allow publisher flush. Set a response-size ceiling and report gaps or truncation. Fetch the source again and compare its digest before projecting any source overlays. |
| Delete and verify | Persist the capture result atomically and delete the owned profiler, including on collection failure. Confirm absence by readback. Surface cleanup separately so a replayable bundle remains usable when cleanup is pending. |
| Recover | On reconnect, revalidate the target and compare the profiler with the recovery record. Resume stop, collect and delete for an owned object whose identity and configuration still match. Leave a changed or unverified object for explicit operator resolution. Treat authorization failures and unavailable status as uncertain. |

A client deadline triggers explicit stop even if the panel closes. On
21.1.0.1, the period starts separately for each TMM at its first matching
request. Each TMM flushes at expiry. Idle TMMs can still be armed after the
client's deadline, so expiry establishes neither a device-wide deadline nor
permission to delete. A fresh session can recover an owned profiler by name,
stop it, collect and then delete. Deleting a running profiler loses buffered
records. After a failed or unacknowledged stop, keep the recovery record and
the object for another stop attempt. The one-enabled-profiler restriction
applies across clients. Keep a queued local session waiting when another
profile is active and leave unrelated profilers under their owner's control.
The lifecycle is qualified on the standalone build with the tested publisher.
Shipping managed capture requires a controller and separate qualification
of the chosen log collection and role setup. [Lifecycle transcript](bigip-21-profiler-lifecycle.md)

The tested log endpoint returns newest-first lines in
`apiRawValues.apiAnonymous` and accepts an absolute UTC timestamp ending in
`Z`. Preserve appliance delivery order and the raw time field. Retry using
the same bounded window and parse readbacks as snapshots, so rereads do
not accumulate duplicates. Retain multiplicity of identical lines within
a snapshot. Exclude identifiable pre-start records, then filter by the
requested virtual, event and reconstructed rule boundaries. The observed
format has no profiler session ID. Shared log traffic, clock uncertainty
and overlapping captures can prevent exact attribution. Retain ambiguous
and truncated records as such and exclude unrelated records from the bundle.
Use the narrower P3 lab cases to qualify a trustworthy clock window and
post-stop retrieval deadline. [Log format and delivery behaviour](bigip-21-rest-api-roles.md#step-3-bounded-profiler-capture)

## Metrics and attribution

**Timing samples.** Use the nested rule/event rows and keep the returned
priority, identities, units and integer precision. Distinguish zero from a
missing field. Graph the reported cycle statistics as cumulative-population
values at each poll. Derive executions per second from a non-negative count
delta and the actual monotonic interval between samples. A decrease, device
change or rule revision invalidates the baseline. Average, min and max
statistics are not delta counters. The verified response exposes no total
cycles, so the first release has no interval CPU cost derived from differences
of reported averages. Counter resets remain independent admin operations.
[Counter response and sample](bigip-21-rest-api-roles.md#step-2-legacy-timing-counters)

**Trace records.** Decode occurrence type, virtual, subject, TMM context,
flow and tuple where present. Preserve trailing fields with unknown semantics.
Parse syslog framing separately and keep malformed rows and truncation
notices visible as capture-quality evidence. Reconstruct nested entry/exit
frames within device, virtual, TMM and flow scope. Validate ordering within a
scope before stepping it. Preserve original order for inspection and flag
unresolved ordering. The raw microsecond field measures appliance emission time. Use the
reconstructed order within a flow and leave event times and durations
unavailable from these records. Rule filters can still let outside-rule
native command records through. Attribute those only when ownership is
supported by boundaries. [PERF-3 reconstruction limits](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)

**Counts and source.** Count observed command entries once per invocation;
keep native entry/exit as a distinct layer of the same replay. Keep opcode
occurrences in a separate count. Retain each observed opcode with its own
input line and enclosing frame for stepping. A partial event may expose
its attributable prefix in replay. Only complete groups contribute to
aggregate counts. For the flamegraph, aggregate represented
occurrences by stack path, adding each weight to its ancestors once.
Default to command-VM invocation count, with an opcode count toggle if
available. The desktop VS Code extension bundles `d3-flame-graph` locally for
zoom and frame layout. Widths show proportions and labels preserve exact
occurrence counts. A time-ordered flame chart needs event timing evidence
from [LAB-16](bigip-lab-evidence-register.md). Mark incomplete and ambiguous
groups and restrict folded export
to reconstructable stacks. A compiler-derived control-flow graph can help
navigate source. V1 annotates a unique handler range from the verified
snapshot. Multiple plausible handlers or stale source show candidate
locations or the captured revision. The local compiler's instruction spans
do not locate TMM opcodes in a device trace. [Event range extraction](../../../rust/tcl-syntax/src/event_handler.rs) · [Control-flow diagrams](../../../rust/tcl-diagram/src/graph.rs)

**Instruction attribution.** The lab mapped 1,000 complete requests to unique
paths in the resident bytecode for a matching deployed-source digest. A
build-qualified mapper must accept that digest and a matching instruction
map as inputs, reproduce omitted records for the measured store or increment
plus pop and comparison plus conditional jump fusions, and distinguish
ambiguous, incomplete and unmatched traces. Publish branch denominators
from resolved paths with the number of excluded event occurrences. The
resident bytecode was collected as a privileged lab control. A supported
REST acquisition path is still needed for automatic editor attribution.
[Source and branch evidence](bigip-21-source-costs.md)

**Cost and latency.** Show event cycles in the units returned by the
appliance. The observed baseline had zero minimums and noisy averages.
Treat small differences as unqualified. Line duration needs explicit
region timing. For cross-leg intervals, join instrumented request markers
and the backend tuple within the same device clock domain. Absolute times
across hosts require a measured clock offset with an uncertainty bound
for each device or capture, especially when NTP is unsynchronised. The
observed offset of about 17.18 s applies to that lab run.
[Timing and cross-leg evidence](bigip-21-source-costs.md)

## Implementation boundaries and session format

Use the managed appliance adapter for per-device stats, capture and
recovery. The initial driver is iControl REST. The editor and report
consume typed observations, and trace normalisation works on saved
records independently of the driver. [Managed appliance adapter](bigip-managed-adapter.md)
Expose narrow operations for inventory, timing, connections, capture,
recovery and replay through a versioned local CLI interface. The editor
extension negotiates a protocol version and communicates with the CLI over
local stdio using request IDs and typed replies. It keeps secrets in its
secret store when it owns the connection, and sends the webview only
presentation data and stable IDs. The first interactive client is VS Code.
Other editors can use the CLI and the shared session schema without
implementing REST. The language server owns source, symbol and control-flow
analysis. It receives source documents and ranges through its usual
interfaces, with no appliance credentials or mutable capture state. Reuse
the Compiler Explorer pattern for revealing a range. [REST transport](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/transport.rs) · [Object addressing](https://github.com/bitwisecook/bigip-control-rs/blob/0b72a0fba2e8f235a79b8c4108d461d87179833dcd137d9c8e6440d92ddb4c6f/rust/tcl-bigip-rest/src/api.rs) · [Editor range navigation](../../../editors/vscode/src/compilerExplorer.ts)

Schema version 1 has a manifest, source snapshot, timing samples, filtered
occurrences, matched frames and optional connection observations. The
manifest records backend, device/build, selected scope, source digest,
capture state, clock and unit metadata, completeness and unresolved
attribution. The reader validates schema version, size and IDs. Encode large counters,
flow IDs and raw device timestamps losslessly across the CLI boundary. Renderers
consume normalised rows and frames, independent of REST response shape.
An imported session has the capabilities recorded in its manifest. Preserve
sensitive source or variable detail only as requested in export, and filter
out unrelated log records before persistence. Capture quality is visible
both during replay and in the exported bundle.

## Acceptance and build order

1. **Read-only slice.** Replay the pinned REST transcript as mock responses
   for inventory, stats and connections. Verify role denials, ordered
   attachments, cycle labels, missing fields, high-precision integers and
   baseline invalidation. Demonstrate parsing the before/after workload
   with ten observed invocations.
2. **Managed capture.** On the verified build with the intended identities,
   exercise permission checks, short periods, explicit stop, expiry,
   disconnect and reconnect, denied retrieval, uncertain mutations and
   duplicate cleanup. Show that capture records arrive and the temporary
   object is absent after each managed run. Test the single-account and
   split-account profiles independently.
3. **Replay and editor.** Verify local-syslog framing, reversed and shuffled
   results, interleaved TMM flows, log overlap, leaked outside-rule
   commands, partial stacks, record-limit notices, source revision changes
   and JSON round trips. Exercise cross-selection, incomplete capture
   states, and the absence of time or branch claims in count-only replay.
   Use the independent HTTP/2, reselection and teardown fixtures to check that
   connection details never imply a request-level correlation.
