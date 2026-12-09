# BIG-IP 21 and TMM follow-up tests

Use an isolated BIG-IP 21.x lab. The reference traffic stack is BIG-IP VE **21.1.0.1 build 0.0.26** with LTM, TCP and HTTP profiles, and HTTP/1.1. Use the same build when available. Record different builds and profile stacks as separate runs. The earlier `be65b55` run covers R1, H1, and S1–S6 in that configuration. [Prior appliance results](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-appliance-confirmation.md)

The recorded BIG-IP 21.1.0.1 run covers LOAD-1 through SCOPE-1 as listed in that run's version of the runbook. The open comparisons cover arithmetic completion in LOAD-2, equality precedence in RE-3, distinct HTTP/2 stream IDs in STATE-3, selected-member field getters in STATE-4, table count touch behavior in STATE-6, attached TCP teardown in STATE-8, and VM instruction profiling in PERF-3. [BIG-IP 21.1 follow-up results](https://github.com/bitwisecook/tcl-lsp/blob/a73be3d3553b34cda4148f63759f5f4c6e8c6d74/docs/design/f5/bigip-21-follow-up-results.md)

Those open comparisons were measured on 2026-12-08 on the same build. The results and the evidence for both runs are linked under [Collected evidence](#collected-evidence).

Use temporary objects, synthetic values, marked requests, and small bodies. The echo backend should return the exact request target, headers needed by the case, body length and bytes, and a backend connection ID. A client marker should survive independent of the rule variable being tested. Run the correctness cases with tracing and the timing cases without per-request tracing. Remove the temporary objects after capturing the results.

Work through the core cases first. The extended cases depend on profiles, a second pool member, a test data group, or GTM availability. Mark individual rows `measured`, `rejected at load`, `unavailable`, or `blocked`. Include the reason and whatever evidence was captured. A stable load rejection or command error is a result.

| ID | Area | Priority |
| --- | --- | --- |
| LOAD-1 | Rule size and Unicode storage | Core |
| LOAD-2 | Expression math functions | Core |
| RE-1 | Regex and string-operator equivalence | Core |
| RE-2 | Regex address and hostname controls | Core |
| RE-3 | Bare `matches` semantics and precedence | Core |
| PERF-1 | TMM regex event timing | Core |
| HTTP-1 | Whole-query versus named extraction | Core |
| HTTP-2 | Path boundaries, normalization and snapshots | Core |
| HTTP-3 | Host, duplicate headers and authority | Core |
| STATE-1 | Response commitment and cached headers | Core |
| STATE-2 | HTTP collection thresholds and generations | Core |
| STATE-3 | Concurrent HTTP/2 streams | Extended |
| STATE-4 | Retry, OneConnect and load-balancer reselection | Extended |
| STATE-5 | Timers across request boundaries | Core |
| STATE-6 | Table timeout, lifetime and access | Extended |
| STATE-7 | Rule-load acceptance versus `RULE_INIT` execution | Extended |
| STATE-8 | TCP collection, side and release | Extended |
| GROUP-1 | Data-group direction, ordering and exact lookups | Core |
| PERF-2 | Repeated value transformations and data-group lookup timing | Extended |
| PERF-3 | iRule VM instruction profiling | Extended |
| SCOPE-1 | Second build or GTM vocabulary | Extended |

## Evidence and cleanup

Use the repository's F5 evidence fields for each reported observation. [F5 evidence contract](../registry/dialect-and-package-registry-redesign.md#02-f5-evidence) · [Evidence types](../../../rust/tcl-registry/src/f5/evidence.rs)

| Context | Build | Observed fact | Provenance |
| --- | --- | --- | --- |
| Execution context, appliance model, role, and traffic stack where applicable | Exact release and build from `show sys version` | Case outcome and result or counter with its unit and scope | Probe ID, results section, raw transcript, source, and E4 status |

Label host Tcl results as host evidence. Keep unmeasured contexts unknown and scope runtime conclusions to the build and context that produced them.

Use the E4 driver for eligible unattached probes. Give each created object a unique `__tcl_lsp_probe_*` name, check the exact name before creation, and abort on a collision. Use an `EXIT` trap limited to the probe-owned names, verify absence after deletion, and leave the saved configuration untouched. Record APL contexts as `Unknown` where the required presentation runner is unavailable. [Probe and cleanup procedure](../../../scripts/dev/bigip-probes/README.md#cleanup)

A traffic run attaches a rule to a virtual server. Record it as appliance traffic evidence with `e4_conforming: false`, including the attachment and the reason for the deviation. Use an isolated test virtual and the same named-object and cleanup controls. Record LTM or GTM, client and server protocols, profiles, the rules in attachment and priority order, and the scope of any temporary instrumentation. Capture its initial and restored state. [Traffic evidence and conformity](bigip-irule-parser-measurements.md#what-this-run-did-not-do)

Preserve the exact rule body or fixture revision, driver and inputs, setup and teardown output, and raw measurements or full errors. Use the probe layout for definitions, materialized rules and transcripts. Each summary row should identify the source and state what was actually observed, including load versus execution and the measurement unit. Add a hermetic model fixture when a measured semantic difference is consumed by the analyser. [Probe layout](../../../scripts/dev/bigip-probes/README.md#layout)

### Collected evidence

Each case has a four-field evidence record in the results file. [Evidence records](bigip-21-follow-up-results.md#evidence-records)

The 2026-12-07 run's client-side notes were not retained. Its appliance-side log, audit and cleanup records were recovered on 2026-12-08. That run attached rules to `bnc*` test virtuals and saved the configuration during the run. The saved configuration still holds 48 of its objects. [Cleanup and E4 status of the 2026-12-07 run](bigip-21-follow-up-results.md#cleanup-and-e4-status-of-the-2026-12-07-run) · [Recovered appliance records](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/)

The 2026-12-08 comparisons used probe-owned names, collision checks, teardown at exit, absence proofs and no configuration save. [Transcripts](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/) · [Loaded objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/) · [Drivers](../../../scripts/dev/bigip-probes/lib/fu21/)

| ID | 2026-12-07 run | 2026-12-08 comparison |
| --- | --- | --- |
| LOAD-1 | [Results](bigip-21-follow-up-results.md#load-1-rule-source-size-limit-and-unicode-storage) | — |
| LOAD-2 | [Results](bigip-21-follow-up-results.md#load-2-math-function-lookup-vs-evaluation) | [Results](bigip-21-follow-up-results.md#load-2-arithmetic-completion-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/LOAD-2-arith-20261208T100610Z.txt) |
| RE-1 | [Results](bigip-21-follow-up-results.md#re-1-regex-vs-string-operator-equivalence) | — |
| RE-2 | [Results](bigip-21-follow-up-results.md#re-2-regex-address--hostname-controls) | — |
| RE-3 | [Results](bigip-21-follow-up-results.md#re-3-bare-matches-semantics-and-precedence) | [Results](bigip-21-follow-up-results.md#re-3-equality-tier-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/RE-3-equality-20261208T100739Z.txt) |
| PERF-1 | [Results](bigip-21-follow-up-results.md#perf-1--tmm-regex-event-timing-slot-4) | — |
| HTTP-1 | [Results](bigip-21-follow-up-results.md#http-1--whole-query-vs-named-extraction) | — |
| HTTP-2 | [Results](bigip-21-follow-up-results.md#http-2--path-boundaries-normalization-snapshots) | — |
| HTTP-3 | [Results](bigip-21-follow-up-results.md#http-3--authority-and-duplicate-headers) | — |
| STATE-1 | [Results](bigip-21-follow-up-results.md#state-1--response-commitment-and-cached-headers-across-handlers-slot-3) | — |
| STATE-2 | [Results](bigip-21-follow-up-results.md#state-2--http-collection-thresholds-and-generations-slot-3) | — |
| STATE-3 | [Results](bigip-21-follow-up-results.md#state-3--concurrent-http2-streams-slot-4) | [Results](bigip-21-follow-up-results.md#state-3-stream-ids-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-3-stream-ids-20261208T101619Z.txt) |
| STATE-4 | [Results](bigip-21-follow-up-results.md#state-4--selection-attachment-retry-and-reselection-slot-4) | [Results](bigip-21-follow-up-results.md#state-4-field-getters-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-4-field-getters-20261208T101755Z.txt) |
| STATE-5 | [Results](bigip-21-follow-up-results.md#state-5--timer-scope-across-request-boundaries-and-closure-slot-3) | — |
| STATE-6 | [Results](bigip-21-follow-up-results.md#state-6--table-timeout-lifetime-and-touch-slot-4) | [Results](bigip-21-follow-up-results.md#state-6-count-and-touch-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-6-count-touch-20261208T102033Z.txt) |
| STATE-7 | [Results](bigip-21-follow-up-results.md#state-7--rule_init-execution-vs-rule-loading) | — |
| STATE-8 | [Results](bigip-21-follow-up-results.md#state-8--tcp-collection-side-and-release-slot-3) | [Results](bigip-21-follow-up-results.md#state-8-attached-teardown-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-8-attached-teardown-20261208T102220Z.txt) |
| GROUP-1 | [Results](bigip-21-follow-up-results.md#group-1--data-group-direction-ordering-exact-lookups) | — |
| PERF-2 | [Results](bigip-21-follow-up-results.md#perf-2--repeated-transformations-and-data-group-lookup-timing-slot-4) | — |
| PERF-3 | Not run | [Results](bigip-21-follow-up-results.md#perf-3-vm-instruction-profiling-2026-12-08) · [Transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-20261208T103406Z.txt) |
| SCOPE-1 | [Results](bigip-21-follow-up-results.md#scope-1-second-build--gtm-vocabulary) | — |

The iControl REST access an editor integration needs (rule attach, legacy timing counters, profiler lifecycle and retrieval, and flow data) was measured per role on 2026-12-08. [REST minimum privilege](bigip-21-rest-api-roles.md)

The same day, queued REST transactions were tested against a competing writer, and resident TMM bytecode was captured with its source map. [REST transactions](bigip-21-rest-transactions.md) · [TMM bytecode](bigip-21-tmm-bytecode.md)

On 2026-12-09 the editor-integration gaps were probed over REST: cooperative transaction fencing, the managed profiler lifecycle, and source costs, branch percentages and cross-leg latency. [Transaction fencing](bigip-21-transaction-fencing.md) · [Profiler lifecycle](bigip-21-profiler-lifecycle.md) · [Source costs](bigip-21-source-costs.md)

## Rule loading

### LOAD-1 · Measure the rule-source limit

1. For each available submission surface (`tmsh`, REST, GUI), submit a small ASCII rule and read its body back through that surface. Then submit the same inert rule padded to **65,518, 65,519, 65,520 and 65,521 body characters**. Use a comment or inert braced value as padding. Keep the rule name, partition, and surrounding code fixed.
2. Around the first transition between accepted and rejected, substitute one ASCII character with `é` and then with `🙂`. First confirm each character works in a short rule through that surface. Repeat the ASCII boundary case with one leading and one trailing blank line, changing one factor per row. Add a CRLF submission on the surfaces that preserve the line endings.
3. Record the submitted body and wrapper sizes separately in UTF-8 bytes, Unicode scalar values, and UTF-16 units. Save the exact read-back body for accepted cases and the full error for rejected cases. Record any stripping, conversion, or newline folding. A syntax or transport rejection and a storage-limit rejection need separate rows.

This determines the threshold and source unit that IRULE2201 can use for each measured surface. [F5 rule size](https://my.f5.com/manage/s/article/K9204) · [F5 Unicode handling](https://my.f5.com/manage/s/article/K000163014)

### LOAD-2 · Separate math-function lookup from evaluation

Load one small rule per expression. In `CLIENT_ACCEPTED`, run `set result [expr {EXPRESSION}]` and report the value or caught runtime error if the rule loads. Use `abs(-2)`, `double(2)`, `int(2.75)`, `rand()`, `round(2.75)`, `srand(1)`, `wide(2)`, and `sin(0.0)`. For `rand()` and `srand(1)` capture success and value type. Include `2 + 3`, `abs()`, `tcl_lsp_probe_missing(1)`, and `set(1)` as controls for ordinary arithmetic, wrong arity, an unknown function, and an ordinary command name used as a function. As a second group, check `ceil(2.25)`, `floor(2.75)`, `sqrt(4)`, `min(1, 2)`, and `max(1, 2)` if time allows.

For the accepted first group, repeat in an `if` condition with a simple numeric comparison. Keep the function and arguments the same. For each row record the exact load result and the separate evaluation result. Use the same expressions on stock Tcl 8.4 as the comparison. Send the literal error text for arity and lookup independently. [Prior parser measurements](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-irule-parser-measurements.md)

For the arithmetic completion follow-up, repeat with one literal, braced expression per rule. In the handler, check `set code [catch {expr {EXPRESSION}} result]`. Record the load response, catch code, exact result, and `errorCode` after an error if TMM exposes it. Record the Tcl patch level if available. Keep the braces around the expression so the comparison includes the same short-circuit behavior as a braced iRule condition.

| `EXPRESSION` | What the result identifies |
| --- | --- |
| `1 % 1.5`, `1.5 % 1`, `1 % 0.0` | Evaluation completion for a floating-point operand in either position, including a zero-valued operand |
| `5 % 2`, `1 / 1.5` | Ordinary integer remainder and floating-point division controls |
| `0 && (1 % 1.5)`, `1 \|\| (1 % 1.5)` | Successful results when the operand is skipped |
| `1 && (1 % 1.5)`, `0 \|\| (1 % 1.5)` | Completion when an otherwise identical branch reaches the operand |

Stock Tcl 8.4.6, 8.6.16, and 9.0.5 returned catch code `1` for the three direct remainder cases. The error payload varies across those versions. Use the TMM observation to determine whether a subsequent operand can run when a condition reaches that arithmetic operation.

## Regex correctness and measured cost

### RE-1 · Check each proposed string-operator replacement

Use a braced constant pattern and a variable holding the short subject. Compare both booleans and both completion codes. Construct newline subjects inside Tcl with a double-quoted escape so the test reaches the operator independent of HTTP transport.

| `matches_regex` pattern | String expression | Subjects |
| --- | --- | --- |
| `abc` | `contains {abc}` | `abc`, `xabc`, `abcx`, `ABC`, empty, leading and trailing newline |
| `^abc` | `starts_with {abc}` | Same set |
| `abc$` | `ends_with {abc}` | Same set |
| `^abc$` | `equals {abc}` | Same set |
| `^a\.b$` | `equals {a.b}` | `a.b`, `axb`, `A.B`, `a.b` plus trailing newline |
| `^/api/health$\|^/api/` | `starts_with {/api/}` | `/api/health`, `/api/v2`, `/api`, `/other` |
| `^(?:ab){2}c$` | `equals {ababc}` | `ababc`, `abc`, `abababc`, empty, `ababc` plus trailing newline |
| `\Aabc\Z` | `equals {abc}` | `abc`, `xabc`, `abcx`, empty, leading and trailing newline |

Add controls `(?i)abc` on `ABC`, `(?n)^abc$` on a subject containing an `abc` line surrounded by other lines, and `abc|def` on `def`. Record the original match and the corresponding plain `contains` or `equals` result to establish the boundaries of the rewrite. Keep the pattern text in the result so escaping can be checked.

### RE-2 · Check network-shaped patterns on ordinary values

- IPv4 separator control. Compare `^192.0.2.42$` and `^192\.0\.2\.42$` on `192.0.2.42`, `192x0x2x42`, and `192.0.2.43`.
- IPv6 literal brackets. Compare `{^[2001:db8::1]$}` and `{^\[2001:db8::1\]$}` on `[2001:db8::1]`, `2001:db8::1`, `2`, and an empty string. Use a braced Tcl word for the bracketed subject. Repeat with one double-quoted representation that deliberately preserves the literal brackets and report the effective pattern.
- FQDN separator control. Compare `^api.example.test$` and `^api\.example\.test$` on `api.example.test`, `apixexamplextest`, `API.example.test`, `api.example.test.`, and `api.example.test:8080`. Repeat with `regexp` and `matches_regex`. For the getter input controls use the actual values measured in HTTP-3.

Return each boolean or caught error. These controls establish separator, bracket, case, and authority boundaries for W316. The recorded pattern should reflect the string the regex engine received after Tcl word processing.

### RE-3 · Distinguish `matches`, `matches_glob`, and `matches_regex`

In separate logged expressions, evaluate `{"abcd" matches "bc"}`, `{"abcd" matches "ab*"}`, and `{"abcd" matches "abcd"}`. Compare the same operands with `equals`, `contains`, `matches_glob`, and `matches_regex`. Then compare `{1 or 0 matches 0}`, `{(1 or 0) matches 0}`, and `{1 or (0 matches 0)}`. Record load and evaluation separately for every expression. This pins bare `matches` semantics and binding power independently of the regex rewrite cases. [Prior parser questions](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-irule-parser-measurements.md#what-the-model-now-needs-from-a-next-run)

To compare the equality tier, evaluate `{a} matches {a} equals 1` and `1 equals {a} matches {a}`, each with both parenthesizations. Repeat for the pairs formed by `matches_glob` and `matches_regex` with `equals`, `eq`, and `==`. Also compare bare `matches` with `eq` and `==`. For each expression record the exact text, load outcome, and caught evaluation result. Use an unparenthesized row only where its two parenthesized controls differ in result or completion.

### PERF-1 · Measure the cost of ordinary regex operations in TMM

Use the same paced, low-rate request sequence and isolated virtual for each rule. Use the fixed subject `/api/health`. Check each operation once with tracing, then time one operation per event with tracing disabled. Use an empty `HTTP_REQUEST` baseline, `starts_with {/api/}`, a boolean `matches_regex {^/api/}`, boolean `regexp {^/api/}`, and `regexp -inline {^(/api/)([a-z]+)$}`. Add a paired boolean run with the same capture pattern so the result mode is the only change. An optional ordinary miss uses `/other` with the same fixed patterns.

Save the first invocation separately, then run several equal warm batches, such as three batches of 16 requests per variant. Alternate the baseline between variants, use the same connection policy and request schedule, and record the before and after timing counters and event counts with their units. Use `timing on` and record its placement, the measured event, counter reset and read methods, TMM scope, and any aggregation or update delay. These are whole-event counters. Retain the empty and getter-only controls alongside the timed rules and report the variation across batches. Label any derived difference as an event-level comparison. [F5 iRule timing](https://clouddocs.f5.com/api/irules/timing.html)

## HTTP components

### HTTP-1 · Compare whole queries and named selection

Send exact request targets `/lab`, `/lab?`, `/lab?k=`, `/lab?k`, `/lab?k=one&k=two&blank=`, `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb`, and `/lab?k=a%2520b`. Keep the raw target in the client and backend trace. For every accepted request compare:

```tcl
HTTP::uri
HTTP::uri -normalized
HTTP::query
HTTP::query -normalized
URI::query [HTTP::uri]
URI::query [HTTP::uri -normalized]
URI::query [HTTP::uri] k
URI::query [HTTP::uri -normalized] k
```

For the named forms also try `blank`, `plus`, `encoded`, and a missing key on the applicable rows. Log each value with length and delimiters so an empty string is visible. Capture a caught option or command error as its own result. Repeat on a fresh request after `HTTP::query {k=three&k=four}` and after `HTTP::query {}`. Save a pre-setter URI and query and read both saved values and the live getters afterward. This captures duplicate precedence, decoding, empty versus absent in the URI, and whether the whole-query replacement preserves each observed value. [F5 URI::query](https://clouddocs.f5.com/api/irules/URI__query.html) · [F5 HTTP::query](https://clouddocs.f5.com/api/irules/HTTP__query.html)

### HTTP-2 · Determine when URI and path are interchangeable

1. Send `/api/health`, `/api;v=1/health?x=1`, `/api%2fhealth?x=1`, `/api/./health?x=1`, and `/api//health?x=1`. Record `HTTP::uri`, `HTTP::path`, and `HTTP::query` raw and with `-normalized`, a separate `URI::decode` of each raw component, and the target the backend receives. Compare fixed prefix `/api/`, fixed suffix `/health`, and exact `/api/health` decisions on each input where relevant. Keep those three policy kinds separate.
2. Resend the same route in absolute form as `http://api.example.test/api/health?x=1`. Run the same getter and prefix controls with `class match` against GROUP-1's literal prefix data group. Also record the getter outcomes for `OPTIONS *` if the profile accepts it. Capture any parser rejection before the rule runs.
3. For `/api/health?x=1`, save the six getter values. On separate requests apply `HTTP::path {/api/v2}`, `HTTP::uri {/api/v2?x=2}`, or `HTTP::query {x=2}` once. Report the saved values, new raw and normalized reads, and backend target. This distinguishes saved value provenance, fresh reads, and a setter's mutation scope.

[F5 HTTP::uri](https://clouddocs.f5.com/api/irules/HTTP__uri.html) · [F5 HTTP::path](https://clouddocs.f5.com/api/irules/HTTP__path.html)

### HTTP-3 · Observe authority and duplicate-header behavior

For HTTP/1.1 record `HTTP::host` and `HTTP::header value Host` for `api.example.test`, `API.example.test:8080`, `api.example.test.`, `192.0.2.42:8080`, and `[2001:db8::1]:8080`. Report raw strings and their default `string trim` and `string tolower` results. Compare the HTTP/2 `:authority` equivalent if STATE-3 is available. Record client-declared authority, displayed host, and backend-observed host separately. Use the observed host strings for RE-2's getter-based cases.

On a separate HTTP/1.1 fixture use synthetic `X-Lab-Value` headers containing `first` and `last`, with different casing of the field name. Run once on the request and once on the response. Record explicit `HTTP::header value X-Lab-Value`, shorthand `HTTP::header X-Lab-Value`, plural `HTTP::header values X-Lab-Value`, and `HTTP::header count X-Lab-Value`. Include a missing-header control. Repeat with one lab value inserted through iRules to distinguish the observed message order from insertion behavior. [F5 HTTP::host](https://clouddocs.f5.com/api/irules/HTTP__host.html) · [F5 HTTP::header](https://clouddocs.f5.com/api/irules/HTTP__header.html)

## BIG-IP state transitions

### STATE-1 · Observe commitment and header cache across handlers

Start with the measured S1 local-response and next-request case. Use two marked handlers on the same virtual. The first either forwards normally or calls `HTTP::respond` and returns. The second catches explicit and shorthand reads for one header and the values of `HTTP::has_responded`, `HTTP::path`, and `HTTP::uri`. Record its event and side. Compare distinct priorities, equal priorities with a fixed attachment order, and the reverse attachment order. In separate runs substitute a single lab redirect and the ordinary backend response. Send two serial marked requests to check that the second sees its own state. Record actual handler execution, command completion, response status, and whether the echo backend received each request.

### STATE-2 · Observe collection thresholds and generations

Use the S2/S3 four-byte echo fixture. Compare equal thresholds `4 → 4`, increasing `2 → 4`, measured decreasing `4 → 2`, and one nearby decreasing pair `4 → 3` with a caught error. Send `ab`, wait for the first trace or a fixed short interval, then send `cd` and record when handlers actually ran. Include the single `2` and single `4` controls. Run once on each side where supported. Keep priorities fixed within each pair. Log `HTTP::payload length`, the visible bytes, per-side data-event counts, and the backend and client result.

Test a completed two-byte body against a four-byte collection and compare one early explicit release in the collecting handler with the ordinary implicit release. In a separate run collect two bytes of `abcd`, release the first data event, and try to re-arm for two bytes from that handler once. Record the exact call order, results and event generations, using a guard set before the re-arm. Add the no-rearm control. Save any finite client timeout as an outcome with its time and bytes received. [F5 HTTP::collect](https://clouddocs.f5.com/api/irules/HTTP__collect.html)

### STATE-3 · Determine request state across concurrent HTTP/2 streams

Send two marked streams on one client connection. Hold stream A's ordinary echo response until B enters `HTTP_REQUEST`. On A, set a scalar and an array entry. On B, log their existence and value before assigning its own marker. In each response handler record stream ID, the marker supplied by the backend, the current scalar and array entry, and a caught cached request-header read. Compare serial streams, a fresh HTTP/2 connection, and the serial HTTP/1.1 baseline. Record HTTP/2 on the client and server sides separately.

When the overlapping baseline works, have A send a single local response while B forwards normally. Capture the flag and header availability for both streams. Record whether the observed interleaving was achieved before drawing conclusions about sharing or isolation. [F5 HTTP2::stream](https://clouddocs.f5.com/api/irules/HTTP2__stream.html)

On the HTTP/2-to-HTTP/2 stack, use a fresh client connection and confirm that its first stream receives a local response with no backend request. Forward the next marked stream and have the backend echo its own stream ID and connection marker. In `HTTP_RESPONSE`, record the caught `HTTP2::stream` result and the echoed ID. Record the client's stream ID independently. Repeat with fresh connections and include a first-stream forwarding control. The identity comparison requires a row with distinct client and backend IDs.

### STATE-4 · Follow selection, attachment, retry and reselection

Repeat S4's two serial GETs and once-per-connection saved GET retry with and without OneConnect. Set the retry guard before `HTTP::retry`. Capture `HTTP_REQUEST`, `LB_SELECTED`, `SERVER_CONNECTED`, and `HTTP_RESPONSE` in actual order with the marker, connection-local count, `HTTP::has_responded` where callable, selected member, and backend connection ID. Save an otherwise identical no-retry control and the result on a fresh client connection.

Use a separate two-member test pool to produce one controlled `LB_FAILED`. Attempt one `LB::reselect`, setting the guard before the command. Record the caught completion, changed or retained member, ordered events, backend connections, requests received, and client result. Run the corresponding no-action control. The traces should identify a new request attempt, a new load-balancer selection, and a new server connection independently. [F5 HTTP::retry](https://clouddocs.f5.com/api/irules/HTTP__retry.html) · [F5 LB::reselect](https://clouddocs.f5.com/api/irules/LB__reselect.html)

For the field follow-up, repeat the explicit-member case on the measured TCP/HTTP profile stack. Capture the full result of `LB::server` and the caught results of `LB::server pool`, `LB::server addr`, and `LB::server port` before and immediately after the reselect call in `LB_FAILED`, then in the next `LB_SELECTED`. Preserve exact list elements and case. Within one isolated test pool, first use two ports on the same address, then two addresses with a shared port. In a separate row, select a live member of a second test pool to observe when the pool field changes. Log the event and the reselect completion alongside each read. [F5 LB::server](https://clouddocs.f5.com/api/irules/LB__server.html)

### STATE-5 · Observe timer scope across transactions and closure

Schedule a one-shot timer on marked request A. After A responds, start B on the same connection before A's timer fires. Capture A's marker in the scheduled script and store the current request marker in a connection variable that B updates. In the callback record the captured marker, current marker, event or side information available to the callback, caught cached-header read, and caught `HTTP::has_responded`. Compare a run with no B, a run where the client closes after A, and a run that explicitly cancels A's timer. Record the event order and the end of each observation window. Use the same short timer delay for paired rows. [F5 after](https://clouddocs.f5.com/api/irules/after.html)

### STATE-6 · Measure table expiration and touch behavior

Use disposable keys in an otherwise empty lab table and, separately, a dedicated lab subtable. Set finite, distinct idle timeout and absolute lifetime values. For paired keys compare ordinary `table lookup` and `table lookup -notouch` before the idle window expires. Observe each key after the original idle window and after its absolute lifetime, using reads with `-notouch` for observation. Repeat across a second client connection and record whether it sees the entry. Record command completion, timestamps relative to insertion, observed values or misses, and any CPU/CMP scope the appliance exposes for those test connections. Remove the lab keys after the run. [F5 table](https://clouddocs.f5.com/api/irules/table.html)

For a count comparison, run `llength [table keys -subtable $subtable]` and `table keys -subtable $subtable -count` on empty and identical populated test subtables. Put two keys in each populated subtable, with an empty stored value for one and a nonempty marker for the other. Log the raw listing, both counts, and any caught errors.

For idle behavior, use fresh paired subtables and run only one of the two forms per subtable during the idle window. Use a third populated subtable with no intervening read as the control. Observe membership of both keys after their original idle deadlines and before their absolute lifetimes. Use a supported no-touch listing for membership so a stored empty value can still be observed. Record the actual times and repeat with `-notouch` on the listing, and with both `-notouch` and `-count` on the count form. Catch and record option errors. Clean up the temporary subtables.

### STATE-7 · Measure `RULE_INIT` execution separately from rule loading

Create a rule per command. In `RULE_INIT`, emit a unique marker before the call and log its caught completion and result afterward. Test the six compile-accepted cells from the earlier matrix with `HTTP::uri`, `HTTP::status`, `HTTP::respond 200 content {lab}`, `HTTP::collect 4`, `TCP::collect 4`, and `TCP::payload`. Use a simple `set` and read as the positive initialization control. Record exact load messages and execution markers, including how many times initialization ran. Put any companion traffic control in its own rule and use the measured valid event for the command. [Prior event-context matrix](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-irule-parser-measurements.md#event-context-validity-is-enforced-at-compile-time)

### STATE-8 · Determine TCP payload availability and release by side

Use a separate TCP-only echo virtual. On the client side collect four bytes, send `ab` and then `cd`, read the exact bytes in `CLIENT_DATA`, and release. Mark when the backend receives each byte group. Compare with a no-collection control and a bounded run that closes the client connection after one data event without explicitly releasing. Repeat the successful collection and release on the server side in the corresponding server events. For both sides record threshold, data-event order, and caught reads with and without an explicit side scope where the event permits it. This supplies TCP and side-specific transitions independently of STATE-2's HTTP transaction generations. [F5 TCP::collect](https://clouddocs.f5.com/api/irules/TCP__collect.html) · [F5 TCP::release](https://clouddocs.f5.com/api/irules/TCP__release.html)

For the attached teardown comparison, confirm that the backend received the marked payload before closing the connection. Run separate rows with an orderly close initiated by the client and by the backend. Record both socket close sequences, `CLIENT_CLOSED`, and `SERVER_CLOSED` against the same connection marker and an incrementing event sequence. Repeat each row on a fresh connection. Keep the existing pre-attachment close as a control and report any row where one event is absent or the order varies.

## Data groups and repeated work

### GROUP-1 · Compare data-group precedence and results

Create two internal string groups with the same records in reverse insertion order. Use `/api/ → base`, `/api/v2/ → specific`, and `/other/ → other`, with distinct values. Report `class match` and `class search` in `equals` and `starts_with` modes with boolean, matched name, and `-value` where supported. Include `/api/`, `/api/v2/`, `/api/v2/health`, `/api/v`, `/API/v2/`, and a miss. Compare `class names` plus exact `lsearch` against `class match … equals` for exact-key hits and misses, including a record with an empty value. Log enumeration order and the return value or caught error, including empty versus missing. Repeat on an external string group if one is easy to provision. [F5 class](https://clouddocs.f5.com/api/irules/class.html)

### PERF-2 · Compare ordinary repeated work with reuse

Use PERF-1's measurement setup. Run one `URI::decode` on a fixed benign string, two identical decodes of that same input, and one decode with its result consumed twice. Verify the output before timing. Separately compare a known exact key through `class match … equals` and `class names` followed by exact `lsearch`, discarding the index and comparing the same boolean. Use the small GROUP-1 fixture first. A second fixed, modest internal group can check whether the cost difference persists. Keep the group contents and test key identical within each timing pair. Return raw timing and control rows alongside the correctness results.

### PERF-3 · Profile iRule VM instructions

Use the instruction profiler on a build that exposes it and record the exact interface, options, settings, and enablement scope. Record availability on the measured build as a separate row. Use the verified PERF-1 and PERF-2 bodies, the same input and batch schedule, and an empty event plus a getter-only control. Collect profiles in separate runs from `timing on`, with event timing disabled during instruction collection. Preserve correctness outputs and distinguish first execution from warm runs.

Save the raw instruction rows with the rule and event, opcode or instruction identifier, execution count, and any time or sample counters with their units and aggregation scope. Retain source or bytecode locations when the profiler exposes them. Attribute a set of instructions to a Tcl command only when the recorded mapping and the paired control support that attribution. Keep instructions without a source association, shared setup and return work, and counters whose meaning is unknown visible in the transcript. Local Tcl matcher counters remain separate from both TMM measurement methods.

### SCOPE-1 · Check a second build or GTM vocabulary if available

On a second BIG-IP 21.x build, start with LOAD-1's nearest accepted and rejected ASCII cases, LOAD-2's first group, one RE-1 equality case, and HTTP-1's absent and empty query pair. Record a separate platform row. If an isolated GTM listener exists, use a synthetic query and compare load and evaluation of simple arithmetic, the known and missing math-function controls, and a benign `regexp` literal in the appropriate GTM event. Include the exact listener profile and event used. The LTM HTTP experiments depend on LTM HTTP events and profiles.

The earlier interpreter and event-context corpus has its own acceptance matrix for other releases, `tmsh`, iApps, and APL. Record any results from that separate matrix with its original case identifiers. [Parser evidence backlog](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-irule-parser-measurements.md#what-the-model-now-needs-from-a-next-run)

## Results to hand back

Append a result section per case to this runbook or commit a sibling results file and provide its link. Use the four evidence fields for each case and control. Give event-timing and VM instruction results separate observations.

```text
Context
  Execution context, appliance or VE model, role and module
  Virtual, profile stack, client and server protocols, rule order, event and side
Build
  Exact TMOS release and build from show sys version
Observed fact
  Case ID, variant, exact input, matched control and repeat count
  Measurement status and reason for any skipped row
  Load result, command return, caught completion code and exact errors
  Ordered event trace and client/backend observations with their markers
  For counters, measurement method, scope, units, raw values and run order
Provenance
  Probe ID, results section, source and exact rule or fixture revision
  Driver, inputs and raw transcript paths, including setup and teardown
  E4 status, any deviation and its reason, and evidence of restored state
```

For a state trace, preserve the observed order and absent events. For source-size and regex rows, preserve the exact spellings and byte or character counts needed to replay them. The original R1/H1/S1–S6 measurements remain available as the comparison fixture. [Prior appliance results](https://github.com/bitwisecook/tcl-lsp/blob/be65b557ca892de2875053d66dad1b41513f85d2/docs/design/f5/bigip-appliance-confirmation.md)
