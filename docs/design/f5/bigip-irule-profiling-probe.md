# BIG-IP iRule profiling lab probe

This runbook gathers the evidence needed to fetch and attach iRules from an
editor, collect legacy timing and deep execution traces, and render the same
profiling views across backends. Record the result per TMOS build, platform,
identity and transport. The commands and endpoints below are probes. No live
results are recorded here.

## BIG-IP API requirement

Every live editor capability must use a verified, supported BIG-IP API on the
target build. The default integration is native iControl REST. The editor uses
typed operations for inventory, configuration, timing stats, capture control
and evidence retrieval. Keep tmsh and packet tools as independent lab controls.
A shell command transported through a generic execution endpoint does not
qualify as an API capability. Simulator output and imported files can test a
renderer or replay an API capture. They cannot establish live support.

Record the method, resource path, minimum role, version, response fields and
units, and the permission and error behaviour for every operation. Exercise the
whole lifecycle with the intended editor identity. For captures, prove start,
duration limit, state, stop, readback and cleanup over the API, including
reconnect. Classify each capability independently as verified, unsupported,
permission-denied or inconclusive. Expose a live view only when its entire
evidence path is verified, including any packet or source correlation it needs.

## Observed on BIG-IP 21.1.0.1 build 0.0.26

The 8 December 2026 PERF-3 appliance run verified the tmsh profiler lifecycle
and recorded VM traces for all 14 PERF-1/PERF-2 rule variants. The run used
probe-owned objects, collision checks, teardown and absence checks, and left
saved configuration untouched. The later role probe verified REST control and
retrieval of completed captures on the same build. [V1 design and REST evidence](bigip-irule-profiler-v1.md) · [Lab runbook and cleanup evidence](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-runbook.md#evidence-and-cleanup)

- **Execution evidence.** The records expose observed event, rule, command,
  bytecode and variable activity. The tested boolean `regexp` compiled to
  `strmatch` without a `regexp` command invocation. Keep opcode occurrences,
  command invocations and mapped source executions as separate counts.
  The CSV exposes a mnemonic or subject without an instruction offset or
  source location, so repeated instructions require independent attribution
  evidence.
- **Timing evidence.** The leading microsecond field had unverified
  semantics, including inverted ordering between batches. The records
  supply no measured execution cost. Preserve the raw field and use
  validated ordering within a capture scope for replay. Per-line time,
  elapsed flamegraph widths and wait durations require independent
  duration evidence. PERF-1/PERF-2 legacy event timing is a separate
  measurement.
- **Delivery and completeness.** Local syslog received records. The tested
  TCP high-speed-log publisher delivered occurrences after stop, on
  per-TMM connections, and one block arrived out of order. Two batches hit
  the record limit, including a partial request. Mark affected scopes as
  incomplete, preserve truncation notices, and label counts as observed.
  Treat streaming and completed capture retrieval as separate capabilities.
- **Scope.** The rule filter still allowed native command records from
  another rule in the observed flow. Track rule and VM boundaries when
  attributing command counts. The observed interface also exposed
  `rule-filter` and rejected a period of zero with a reported minimum of
  100 ms. Verify limits and filter behaviour per build.

[PERF-3 results](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08)

## Evidence answers for the blocked work

Draft PR #2787 is blocked on three areas. This table records the lab evidence
held as of 9 December 2026 against each one. All of it comes from BIG-IP
21.1.0.1 build 0.0.26. Each row is open until every evidence item it requires
is `verified`.

| Area and question | Status | Evidence |
| --- | --- | --- |
| Estate writes: does a queued transaction reject a stale write? | verified: no | A stale `generation` or nonmatching `If-Match` on a queued iRule PATCH still reached `COMPLETED` and overwrote the competing write. Objects carry no `ETag`. A separate fence is therefore required. [REST transactions](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/docs/design/f5/bigip-21-rest-transactions.md) · [Transcript](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/scripts/dev/bigip-probes/results/bigip-21-follow-up/REST-transactions-20261208T180552Z.md) |
| Estate writes: duplicate fence creation is rejected | not-run | No capture. See [cooperative transaction fencing](#qualify-cooperative-transaction-fencing). |
| Estate writes: a later failing command rolls back the fence and earlier changes | not-run | No capture. The transaction runs above cover only successful commits. |
| Estate writes: verified absence and a monotonic epoch across delete and recreate | not-run | No capture. Absence was proven only at the end of probe cleanup, not as a fence baseline. |
| Managed profiling: lifecycle and least role over REST | verified | `manager` creates and deletes a profiler. `irule-manager` starts and stops one. Records reach the log only after stop. Teardown ended with absence proofs. [REST minimum privilege](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/docs/design/f5/bigip-21-rest-api-roles.md) |
| Managed profiling: timer expiry | not-run | The build rejected a zero period and reported a 100 ms minimum. No run let a period expire unattended. [PERF-3](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08) |
| Managed profiling: disconnect recovery and cleanup on reconnect | not-run | No capture. |
| Source costs: deployed-revision instruction map | verified for the synthetic probe | Resident TMM bytecode was captured with source bytes, literals and a command map from each command's PC range to its source range. The validator passes. The 45-rule lab corpus is held locally until it has been reviewed for redistribution. [TMM bytecode](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/docs/design/f5/bigip-21-tmm-bytecode.md) · [Artefacts](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/scripts/dev/bigip-probes/results/bigip-21-follow-up/tmm-bytecode/) |
| Source costs: profiler records mapped to that instruction map | unsupported on the observed interface | Records carry a mnemonic or subject without a PC, so repeated instructions cannot be attributed. [PERF-3](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08) |
| Source costs: verified cost counters | inconclusive | Legacy `timing` cycles are aggregated across all four TMMs. Their unit is unreported, and `Minimum` was always 0. Profiler timestamps supply no measured cost. [PERF-1](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#perf-1--tmm-regex-event-timing-slot-4) |
| Branch percentages: verified branch targets | not-run | Static branch targets validate in the captured bytecode. No live branch-outcome counts exist. |
| Request latency: correlated timestamps across connection legs | not-run | `sys/connection` has no timestamps or sequence numbers. Packet timing needs `admin` through `util/bash`, which does not qualify as an API capability. [REST minimum privilege](https://github.com/bitwisecook/tcl-lsp/blob/059e6dd3ce770cdd8bbcc0c9daf285d44e52dd64/docs/design/f5/bigip-21-rest-api-roles.md) |

## Lab setup

Use an isolated BIG-IP with an explicitly selected lab virtual server, an HTTP
client and an origin under your control. Start with plain HTTP, one pool
member, a single request per connection and one active traffic-group owner.
Record TMOS build/hotfix, hardware or VE, TMM count, active device, partition,
route domain, virtual type, profiles, SNAT and pool configuration. Include the
oldest supported release available, a modern VE and hardware where available.
Record skipped combinations.

Use a unique `__tcl_lsp_probe_*` name per run, verify absence before creating
each object, and record the unwind order before any change. Save the original
ordered attachment list. Scope captures to the lab virtual and selected events,
set a device-side duration, and bound log and packet capture size. Use synthetic
requests, payloads and variable values. Keep credentials and tokens out of the
bundle. Use the control fixtures and cleanup conventions in the [existing
BIG-IP probe suite](../../../scripts/dev/bigip-probes/README.md).

Use one rule body per fixture variant and record the exact deployed source.
The origin should return a test request ID, the selected path, and its own
receive/send timestamps where available. Keep the same ID across the client
log, origin log and trace correlation evidence.

| Fixture | Traffic and expected result |
| --- | --- |
| Baseline | One request with a known origin delay, then a fixed batch. Confirm the intended rule, handler and origin response with an independent request tally. |
| Branch | Send 780 API-path and 220 fallback requests. Put the same Tcl or iRules command in both arms. Add a separate run with a duplicate command on one line, a nested substitution, a multi-line command, a loop and a procedure call. |
| Data group | Use a lab-only internal data group with a known key, value and miss. Compare `class match -value` hit and miss with the same request shape. Keep lookup cost, branch outcome and key/value visibility as separate facts. |
| Concurrency | Repeat with interleaved flows, keep-alive and multiple TMMs. Then test HTTP/2 multiplexing, SNAT or connection reuse separately where available. |
| Terminal paths | In distinct runs exercise an iRule-local response and an origin timeout. Verify that the evidence distinguishes those paths from lost capture records. |

## P1. Fetch, validate, configure and attach

Capture the request and response schema, exact command, exit or HTTP status,
role, and independent readback for each operation. Use an existing binding in a
different partition and a test name with a folder component to exercise path
encoding. Probe minimal roles independently for reads, deployment, profiler
control and capture retrieval.

| Operation | iControl REST candidate | tmsh or independent check |
| --- | --- | --- |
| Discover device and context | GET `/mgmt/tm/sys/version` and the required inventory collections. Verify pagination and access scope. | `tmsh show sys version`. Record the runtime owner of the lab traffic. |
| Fetch virtual, rule and dependencies | GET `/mgmt/tm/ltm/virtual/<id>`, `/mgmt/tm/ltm/rule/<id>`, and selected pool, profile and data-group objects. Probe `/mgmt/tm/ltm/data-group/internal/<id>` for the lab class. Test collection results against direct-object responses. | `tmsh list ltm virtual <virtual> rules` and `tmsh list ltm rule <rule>`. Compare ordered attachments, priority declarations, rule bytes, embedded scripts and paths. |
| Create or update a disposable rule | Test POST to the rule collection, then PATCH or PUT as supported by the target. Record the actual source field, required fields and generation or concurrency semantics. | Test `tmsh load sys config merge file <fixture>` using the lab config stanza. Verify source readback and record compiler errors with their locations. |
| Attach, reorder and detach | Test a supported virtual-object update, including whether the rules field replaces the list, and whether a transaction or generation precondition actually protects it. | Test the supported `modify ltm virtual … rules` forms against the lab virtual. Read back the complete list and use two fixture rules with known priorities and distinguishable responses to verify effective ordering. |
| Read stats | Probe GET `/mgmt/tm/ltm/rule/<id>/stats`; record collection versus object differences. | `tmsh show ltm rule <rule>`. Preserve unmodified text and compare against REST and known traffic. |
| Profiler and logging configuration | Test read discovery for the candidate `/mgmt/tm/ltm/rule-profiler` and log object endpoints. Establish whether supported native resources cover reads, writes and start/stop independently. | `tmsh help ltm rule-profiler`, then P3. Record unsupported syntax separately from missing permission. |

Use the rule and virtual IDs returned by inventory and verify that the repository's
encoding handles the returned full paths. Test rejected source, stale remote
generation and a second writer changing attachments between read and write.
Verify the outcome by fetching the rule and the whole ordered attachment list
again. If the API lacks a proven precondition, record that limitation for the
editor's conflict UX. Use the existing REST client for the editor path and SSH
only for the independent lab checks. [REST
object I/O](../../../rust/f5-cli/src/commands/remote/object_io.rs) · [SSH
transport](../../../rust/f5-cli/src/commands/remote/ssh.rs)

F5 documents the iRule and virtual server resources. Confirm stats fields,
profiler operations and telemetry retrieval on the target independently.
[Rule resource](https://clouddocs.f5.com/api/icontrol-rest/APIRef_tm_ltm_rule.html) · [Virtual server resource](https://clouddocs.f5.com/api/icontrol-rest/APIRef_tm_ltm_virtual.html)

## P2. Classify legacy timing data

Run the same fixed workload against the default rule, a top-level `timing on`
variant, a `timing off` variant, and supported per-handler timing forms. Keep
one timed and one untimed handler where supported. Record compile acceptance
and runtime counters independently. Include no-traffic and repeated polls,
runs with multiple TMMs, and runs before and after reload, detach/reattach
and worker failover where available. Observe explicit counter reset only on
the disposable lab rule as a separate experiment. Routine polling uses deltas.
F5 documents default timing from 11.5.0. Verify the report on each target.
[F5 timing reference](https://clouddocs.f5.com/api/irules/timing.html)

For each field, record its path or printed label, unit, integer width, scope
and behaviour. Classify it as a cumulative counter, lifetime statistic,
instantaneous value, or unknown. Verify whether rule/event totals are per
device, per TMM, or scoped differently; test the same rule on two virtuals to
establish whether attribution to one virtual is possible. Preserve raw
integers and distinguish unsupported, denied, missing, observed zero and
counter discontinuity. Establish whether totals, min/max and averages share
the same population. Take differences of verified cumulative fields only.
A reload, identity change or decreasing counter closes the current baseline
until the cause is established. A lifetime min/max is not the interval min/max.

Report cycles and invocation counts directly. Calculate cycles per invocation
from matched deltas with a positive invocation count. Convert to estimated
time or CPU capacity only where the frequency and scope are defensible.
Collect matched workload runs with the profiler off, with basic capture, and
with bytecode or variable capture enabled. Preserve app latency, throughput,
cycle counters and trace loss separately. When comparing cycles with traced
elapsed time, annotate capture overhead, waits, loss and mismatched scope as
possible contributors to the difference.

## P3. Capture and recover deep traces

Probe native API discovery, create/configure, start, stop, state,
occurrence retrieval and teardown independently. Capture an API response
showing the selected virtual server, event filters, occurrence mask,
effective duration and publisher where exposed. Verify cursors, framing,
loss and access scope for any API that returns occurrences. A successful
configuration GET proves only that GET. If the API lifecycle or trace
readback is missing, mark live deep capture unavailable on that build.

On TMOS releases with `ltm rule-profiler` support, use the commands below as
a lab control for the object lifecycle and publisher. Confirm the exact
build's syntax with tmsh help. Preflight publisher
delivery using an isolated session path or a saved log bookmark. The example
uses an existing approved lab publisher. Run the start, traffic and stop
steps from coordinated terminals so the traffic falls inside the capture
window. Set `PROFILER`, `VS` and `PUBLISHER` to validated full lab paths and
`PERIOD_MS` to a short positive limit accepted by the build.

```sh
tmsh create ltm rule-profiler "$PROFILER" \
    event-filter add '{' CLIENT_ACCEPTED HTTP_REQUEST HTTP_RESPONSE '}' \
    vs-filter add '{' "$VS" '}' publisher "$PUBLISHER"
tmsh modify ltm rule-profiler "$PROFILER" period "$PERIOD_MS" \
    occ-mask '{' event rule rule-vm cmd-vm cmd '}'
tmsh list ltm rule-profiler "$PROFILER"
tmsh modify ltm rule-profiler "$PROFILER" state enabled
tmsh start ltm rule-profiler "$PROFILER"
# Drive the selected lab traffic and retrieve the bounded capture.
tmsh stop ltm rule-profiler "$PROFILER"
# Confirm stopped state, then delete the session-owned profiler.
tmsh delete ltm rule-profiler "$PROFILER"
```

Repeat with `var-mod` and `bytecode` enabled separately, then together on a
small batch. Record accepted filters and limits, the effective period, exact
occurrence types, timestamp unit and clock, context/PID and flow identity,
tuples and route domains, depth/PC/operands if present, and entry/exit
semantics. Collect raw CSV with and without syslog framing. Include commas in
a synthetic variable value, truncation, an unknown record, a partial capture
and interleaved flows. Measure loss indicators and whether the publisher
reorders or drops records. Confirm that a disabled occurrence class can be
distinguished from an observed zero.

Exercise a normal stop, timer expiry, client disconnect, duplicate stop,
partial setup and overlapping sessions. Reconnect and verify cleanup on the
same appliance. Stop before deleting the profiler, detach and restore the
complete original rule list where applicable, then delete only probe-owned
objects in dependency order. Record absence proof and any unresolved teardown
in the run manifest. Do not save the probe configuration.

## P4. Prove source attribution and branch counts

1. Snapshot the exact deployed rule and its digest at capture start. Read it
   back at the end. Record rule, event/procedure, build and interpreter
   provenance with any disassembly or source map.
2. Probe whether the live record includes an instruction PC, code-unit ID,
   source location, or only a mnemonic. For any supported disassembly, record
   its instruction ranges and command/source spans and verify them against
   the same compiled unit. Keep stock Tcl and local compiler disassembly as
   labelled controls, with independently verified mapping for each runtime.
3. Compare reconstructed hits with the branch fixture's independent counts.
   Test repeated mnemonics, identical calls in different arms, loops, nested
   command substitutions and an early return. Validate statement executions
   and opcode hits separately. For a multi-line command, highlight its full
   range and count the invocation once on its start line.
4. Record attribution as exact (verified source span), inferred (one
   supported candidate with an evidence trail), ambiguous, or unavailable.
   A frame may contribute to an event or rule aggregate even when its line
   remains unresolved. Reject stale source spans after a source edit and
   test opening the captured revision.
5. For each evaluated branch site, report edge counts and unresolved outcomes.
   Show taken percentages against the observed evaluation count when known.
   Otherwise explicitly show a resolved-only denominator or leave it
   unavailable. Verify that capture loss and ambiguous opcodes cannot imply
   a zero-hit branch.

The local compiler already stamps instructions with source spans and command
boundaries. Use those facts for the local VM adapter and as an independent
control for the editor's source projection. [Compiler
source metadata](../../../rust/tcl-compiler/src/codegen/mod.rs#L734)

## P5. Verify packet and trace correlation

Probe whether a supported BIG-IP API exposes bounded packet or equivalent
per-flow observations, including acquisition, retrieval and cleanup. Use a
scoped, size-limited BIG-IP packet capture and synchronised client and origin
captures as lab ground truth. If API data sees only the two BIG-IP legs on
one clock, label the observed BIG-IP intervals and upstream round trip.
End-to-end and one-way transit require endpoint timestamps on aligned clocks
available through the API evidence path. A Stevens chart requires packet-level
TCP sequence observations. Record the corresponding view as unavailable if
those observations are missing.
Record capture interface and direction, timestamp origin, clock error,
snap length, drops and which release-specific TMM/flow trailer fields are
available. Match both BIG-IP connection legs using verified flow and peer-flow
IDs where present, with scoped tuples, direction, request IDs and time bounds
as corroboration. Verify with SNAT, connection reuse and HTTP/2 stream IDs
where visibility permits. Report encrypted or ambiguous application boundaries
as such.

Use the 21.1 traffic probes as correlation fixtures. One HTTP/2 request used
client stream 3 and backend stream 1. Keep stream IDs scoped to their own
connection leg and link them through independently verified request evidence.
In the retry fixture, the failed member remained visible inside `LB_FAILED`
immediately after `LB::reselect`. Advance the displayed selected member at
the next observed `LB_SELECTED`. In the orderly-close fixture, the initiating
side's close event came first. The two close events could share a timestamp
at millisecond resolution, so retain observed order separately from latency.
[HTTP/2 stream IDs](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#state-3-stream-ids-2026-12-08) · [Reselection](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#state-4-field-getters-2026-12-08) · [Orderly close](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#state-8-attached-teardown-2026-12-08)

Compare these views to the known request ID and the controlled origin delay.

| View | Evidence required and expected behaviour |
| --- | --- |
| Client–BIG-IP–server request ladder | Follow request and response events on both legs and annotate BIG-IP iRule spans. Use aligned observations at both ends for one-way transit and carry the synchronisation error. On a single BIG-IP clock, show ingress-to-egress intervals and the combined upstream round trip. An iRule span inside an interval is part of that interval. Handle local responses, retries and incomplete requests. |
| Stevens TCP chart | Plot time against relative TCP byte sequence by connection leg and direction. Compare segments, retransmissions and sequence wrap to a packet analyser. Align the cursor with the trace only when clock and flow correlation are supported. |
| Deep execution sequence | Reconstruct event, rule, VM and native command lifelines from paired records in the same context. Show variable writes and bytecode as occurrences. Preserve incomplete frames and replay boundaries. |
| Flamegraph and diff | Validate inclusive and self elapsed time against hand-checked spans. Compute self time from covered child intervals without double-subtracting overlaps. Show partial frames and async waits distinctly where supported. Compare equivalent scopes or normalise per invocation explicitly. |

## P6. Qualify performance views by API evidence

| View | Evidence required from BIG-IP APIs |
| --- | --- |
| Timing dashboard and aggregate before/after | Verified rule/event counter snapshots, counter scope and invalidation boundaries. Use matched deltas for invocation rate and cycles per invocation. |
| Latency distributions, slow-request drill-down and phase breakdown | Request-level observations or verified latency buckets with denominator, units and scope. Drill-down also requires per-request identity. Phase breakdown requires matching boundary timestamps. Aggregate timing min/max/average alone cannot recover request percentiles. |
| Per-TMM load and latency | Explicit TMM identity on flow/event measurements and separately scoped utilisation samples where supported. Device-wide CPU values are device-wide. |
| Execution replay and count-weighted stacks | Ordered and scoped occurrences with explicit completeness. Distinguish counts of instructions, commands and source executions. Label stack widths with the measured count and its unit. |
| Inline timings and time-weighted flamegraphs | Verified durations or validated start and end observations with compatible clocks, plus verified source mapping for line attribution. Aggregate event timing is available at its measured scope. |
| Branch percentages and command outcomes | Verified source mapping and branch or outcome evidence. Report unresolved branch outcomes separately and label the denominator. |
| Wait-time view | Explicit wait boundaries or a verified runtime state indicating a wait. A long elapsed span alone is insufficient. |
| Performance budgets | Comparable API samples for the same workload, source revision and capability set. Apply deterministic operation budgets only where counts are directly supported. |

For optional session-table visibility, check whether the read changes expiry
and whether empty-valued keys count as entries. On 21.1, plain `table keys`
refreshed the idle timer, while `-count` and `-notouch` separately left it
unchanged. Both count forms included empty-valued keys. The combined options
were rejected at load in either order. Use this as an observer-effect control
when validating any API-backed table metric.
[Table count and touch evidence](https://github.com/bitwisecook/tcl-lsp/blob/00aaafcb923875e4f3b0f4f05a5215282e40271a/docs/design/f5/bigip-21-follow-up-results.md#state-6-count-and-touch-2026-12-08)

## Editor workflow and backend contract

Use one versioned session format and a shared normalisation layer below the
editor, CLI and web views. Keep native payloads or references to them for
diagnosis. The editor opens a device profile, discovers capabilities, lists
virtuals and attached rules, then fetches an exact source snapshot. A deploy
preview shows source and attachment changes and remote identity before
applying any edit. Capture control exposes the lab scope, available occurrence
classes, duration and current cleanup status. Start, stop and reconnect use
the same session identity. A user can also import a saved bundle or run the
local iRule simulator. Store credentials in the connection or editor secret
store and keep them out of the webview and capture files.

| Adapter | Candidate operations and evidence |
| --- | --- |
| Native BIG-IP API | Inventory, configuration, stats, trace acquisition and flow observations as independently verified by P1–P5. A capture can support only the views for which the API returns sufficient evidence. |
| Local VM / iRule simulator | Source- and opcode-aware records where instrumented, with local elapsed time or a simulated sequence number explicitly typed. The existing synthetic emitter is a format control. [Simulator emitter](../../../rust/tcl-irule-test/tcl/profiler.tcl) |
| Offline trace, stats and packet files | Parse captured capabilities and provenance from a bundle. Replay the same normalised records without a live connection. |

Normalise snapshots, counter samples, occurrences, spans, instructions, branch
edges and packet/request observations. Include a backend/session ID, build,
rule/source digest, TMM and connection/request scope, clock domain and units,
attribution quality and completeness. Use stable IDs for cross-selection.
Report capabilities independently for inventory, writes, counter polling,
live or completed capture, source mapping, branch attribution, variables,
bytecode and packet timing. Validate that timing-only input produces a
counter view, traces drive execution views, and correlated packet data adds
the network views. Cross-highlight the flamegraph, source decorations, branch
edges, sequence diagram and packet cursor when they share evidence. Export
the same session as JSON, HTML, Mermaid sequence and folded stacks where
the corresponding data exists.

Keep device credentials and mutable sessions in the extension host or a local
CLI process. The language server can resolve captured-source symbols, validate
the source digest, project command ranges into document coordinates and supply
control-flow edges from the compiler. If a client needs a profiling-specific
request, negotiate it as an optional capability and return versioned ranges and
stable IDs. Keep device I/O and renderer-specific data out of that request.
VS Code can use editor decorations for hits and self time, hovers for attribution
details, and a linked webview for charts and replay. Other editor clients can
use the same ranges and counters with their native decorations and open the
standalone viewer for interactive diagrams.

Test that reopening a capture preserves selections and line mappings, an
edited document opens the captured source, a network drop can reattach or
surface cleanup status, and a backend without a capability gives a clear
reason in the editor. Browser and editor views should use the same recorded
fixtures and expected totals.

## Editor mockups

The screenshots use illustrative capture values. Use plain text labels for
device names and generic icons for network roles across all editor views.

- [Source and flamegraph](../../screenshots/irule-profiling/source-flamegraph.png)
- [Stevens TCP chart](../../screenshots/irule-profiling/stevens-chart.png)
- [Branch targets](../../screenshots/irule-profiling/branch-targets.png)
- [Client–BIG-IP–server request ladder](../../screenshots/irule-profiling/request-ladder.png)

## REST response captures

Capture request method and path, role and partition, appliance identity,
version and build, complete response headers and sanitised body, and
independent readback where applicable. These are open evidence items.
[Response contract](bigip-rest-response-contract.md)

- [ ] Capture the exact mcpd not-found code for each relevant resource
  and test non-JSON 404 and 503 exchanges during a restjavad restart.
- [ ] Read a rule-less virtual with and without projection and verify
  whether PATCH with `{"rules": []}` clears the rule list.
- [ ] Queue one valid change followed by a failing transaction command.
  Capture the commit envelope, terminal status, failure reason and
  independent readback for both operations. Verify rollback and test the
  duplicate-create failure that cooperative fencing would rely on.
- [ ] Capture a restjavad timeout while mcpd finishes, with a timed
  readback of object and transaction state.
- [ ] Exercise an unknown `$select` field and unsupported `$filter`
  clause. Record all pages, returned identities and response warnings.
- [ ] Record 21.1 UCS save, discovery and chunk transfers for archives
  below and above 1 MiB. Check the asynchronous task candidate and
  record its task identifiers and states if it exists.
- [ ] Verify native removal of a job-owned UCS and its subsequent absence.
- [ ] Measure rule-source PATCH and begin, enqueue, commit and discard
  privileges for transactions. Test the same operation across roles.
- [ ] Capture invalid and expired token 401s, bad credentials, and
  Busy responses and `Retry-After` on actual read paths.
- [ ] Record `sys/version`, local `cm/device` identity under supported
  roles, and the same reads through each enrolled HA peer.

## Qualify cooperative transaction fencing

- [ ] Use independent clients on the same designated writer to read the
  same object revision and queue the same fence creation followed by
  different writes. Commit concurrently.
  Record queued order, both terminal results, and independent readback of
  the fence and protected object.
- [ ] Force a later operation to fail after queueing a new fence. Verify
  that both the fence and every earlier change roll back. Verify the
  success case retains the fence. Record the exact REST payload, kind and
  least role that can create and observe it.
- [ ] Capture a monotonic authoritative epoch across create, delete and
  recreate with verified absence before both creates. Prove a stale
  creator cannot reuse an earlier absence baseline and document when
  old fences can be retired.
- [ ] Capture a disconnected commit and an HA writer change. Reconcile
  using independent fence and object readbacks and verify that normal
  device-group sync preserves the fence.

## Evidence bundle and completion

For each run retain a manifest with the probe ID, date, versions, identity
class, configuration, workload, source digest, capability outcomes and
cleanup proof. Retain ordered attachments before/after, sanitised REST
transcripts and tmsh output, raw stats snapshots, profiler CSV, disassembly,
packet captures or sanitised packet metadata, client/origin ground truth,
and expected normalised counts and durations. Record any redactions that
change bytes or correlation keys. Publish derived fixtures only after
checking that the expected correlations still hold.

Mark each probe `verified`, `unsupported`, `permission-denied`, `inconclusive`
or `not-run` with an artefact reference. The integration decision should
identify supported API paths per build, the complete capture lifecycle, line
and branch attribution confidence, and the live views enabled by verified API
evidence. Record independent lab controls alongside the API results.
