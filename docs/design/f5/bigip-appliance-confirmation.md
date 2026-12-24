# BIG-IP 21.x appliance confirmation

Run this checklist on BIG-IP 21.x using an isolated test virtual and an echo backend with synthetic requests. Use only the listed short regex inputs and a fixed four-byte request body. Capture scalar values and request markers in the logs. Record the exact TMOS minor version and build, platform or VE, LTM/GTM context, attached profiles and rule priorities, and whether the run is HTTP/1.1 or HTTP/2. Keep the appliance trace and the simulator's result as separate evidence for the same case. [Analysis design](https://github.com/bitwisecook/tcl-lsp/blob/3dcd25f300/docs/design/f5/tcl-regex-and-irules-analysis.md)

The appliance results below were collected on 7 December 2026 on BIG-IP
Virtual Edition, TMOS **21.1.0.1 build 0.0.26**, in LTM. The isolated
virtual used the standard `tcp` and `http` profiles with SNAT automap.
The Python HTTP/1.1 client sent the literal request targets, including
the explicit trailing question mark. The echo backend recorded the raw
target, request body, request marker and backend TCP peer port. The S4
OneConnect run added the standard `oneconnect` profile. Rules ran at
default priority 500 unless noted. The fixture was removed after the run.

The simulator comparisons used this branch's checked-in Tcl harness
with Tcl 9.0.3 and TMOS configured as 21.1. The measurements cover
HTTP/1.1 on LTM.

| ID | Question | Status |
| --- | --- | --- |
| R1 | Do the regex commands and the expression operator agree on search, syntax and flags? | Measured |
| H1 | What values do the raw and normalized request accessors return? | Measured |
| S1 | When is a local response visible to another handler, and what continues after the first handler returns? | Measured |
| S2 | When does collection make payload available, and when does it release? | Measured |
| S3 | Which collection request wins when two rules compete? | Measured |
| S4 | What lifetime do request variables and server attachments have across requests and retries? | Measured |
| S5 | What context survives into a scheduled callback? | Measured |
| S6 | What data-group match precedence and enumeration order are observable? | Measured |

## R1 — Regex commands and operator

Attach this rule to the lab HTTP virtual, then send one request to `/__tcl_lsp_regex`. If a command or option is rejected at rule load, save that verdict and retry with that command or option isolated. A load-time rejection and a runtime error are separate observations. This harness passes patterns as data so each compile attempt can be observed independently.

```tcl
when HTTP_REQUEST {
    if {[HTTP::path] ne "/__tcl_lsp_regex"} {
        return
    }
    foreach row {
        {substring {abc} xabcx}
        {absolute-anchor {\Aabc\Z} abc}
        {lowercase-z {abc\z} abc}
        {invalid-group {(abc} abc}
        {invalid-class {[abc} abc}
        {max-repeat {a{255}} a}
        {over-repeat {a{256}} a}
        {wildcard-ip {^[0-9]{1,3}.[0-9]{1,3}.[0-9]{1,3}.[0-9]{1,3}$} 192x0x2x1}
        {literal-ip-separators {^[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}$} 192x0x2x1}
        {ipv6-as-class {^[2001:db8::1]$} d}
        {ipv6-brackets {^\[2001:db8::1\]$} {[2001:db8::1]}}
        {dns-dots {^api.example.com$} apiXexampleYcom}
        {alt-anchors {^alpha|beta$} alphaz}
        {leftmost-longest {(a|aa)} aa}
        {case-option {(?i)abc} ABC}
        {line-option {(?n)^cd$} "ab\ncd"}
        {lookahead {(?=ab)ab} ab}
        {backref {(ab)\1} abab}
    } {
        set label [lindex $row 0]
        set pattern [lindex $row 1]
        set subject [lindex $row 2]
        set a [catch {regexp -about -- $pattern} a_out]
        set b [catch {regexp -inline -- $pattern $subject} b_out]
        set c [catch {expr {$subject matches_regex $pattern}} c_out]
        set d [catch {lsearch -regexp [list $subject] $pattern} d_out]
        set e [catch {switch -regexp -- $subject $pattern {set marker hit} default {set marker miss}} e_out]
        set replaced ""
        set f [catch {regsub -- $pattern $subject _ replaced} f_out]
        set record [list tcl_lsp_probe R1 $label about $a $a_out regexp $b $b_out op $c $c_out lsearch $d $d_out switch $e $e_out regsub $f $f_out $replaced]
        log local0. [string map [list "\n" "\\n" "\r" "\\r"] $record]
    }
}
```

Compare boolean results on the substring, case, lookahead, backreference and malformed rows, and look at the regexp capture values on the leftmost-longest row. If the expression operator rejects a dynamic right operand at load time, repeat the smallest cases as literal operators in individual rules and record the restriction. Compare a single `switch` with literal braced-list arms against the separate-word form as a follow-up. Keep any unsupported flag detail scoped to its command form.

### Appliance result

The combined rule and the isolated `regexp -about -- $pattern` and
`regexp -about $pattern` rules failed to load with `wrong # args`
(`01070151:3`). Adding a subject, as in `regexp -about -- $pattern abc`,
loaded and returned `{0 {}}` (zero capture groups and an empty flag list)
for `abc`. The remaining commands loaded in separate rules, including
`expr {$subject matches_regex $pattern}` with a dynamic right operand.

The table records Tcl results. `{}` denotes an empty result. Successful
calls had catch code 0. Error labels refer to catch code 1 and the
message suffix shown below.

| Row | `regexp -about … $subject` | `regexp -inline` | `matches_regex` | `lsearch -regexp` | `switch -regexp` | `regsub` count and replacement |
| --- | --- | --- | --- | --- | --- | --- |
| substring | `0 {}` | `abc` | 1 | 0 | hit | 1, `x_x` |
| absolute-anchor | `0 REG_UNONPOSIX` | `abc` | 1 | 0 | hit | 1, `_` |
| lowercase-z | E1 | E1 | 0 | E1 | E1 | E1 |
| invalid-group | E2 | E2 | 0 | E2 | E2 | E2 |
| invalid-class | E3 | E3 | 0 | E3 | E3 | E3 |
| max-repeat | `0 REG_UBOUNDS` | `{}` | 0 | −1 | miss | 0, `a` |
| over-repeat | E4 | E4 | 0 | E4 | E4 | E4 |
| wildcard-ip | `0 {REG_UBOUNDS REG_UUNPORT}` | `192x0x2x1` | 1 | 0 | hit | 1, `_` |
| literal-ip-separators | `0 {REG_UBOUNDS REG_UUNPORT}` | `{}` | 0 | −1 | miss | 0, `192x0x2x1` |
| ipv6-as-class | `0 {}` | `d` | 1 | 0 | hit | 1, `_` |
| ipv6-brackets | `0 {}` | `{[2001:db8::1]}` | 1 | 0 | hit | 1, `_` |
| dns-dots | `0 {}` | `apiXexampleYcom` | 1 | 0 | hit | 1, `_` |
| alt-anchors | `0 {}` | `alpha` | 1 | 0 | hit | 1, `_z` |
| leftmost-longest | `1 {}` | `aa aa` | 1 | 0 | hit | 1, `_` |
| case-option | `0 REG_UNONPOSIX` | `ABC` | 1 | 0 | hit | 1, `_` |
| line-option | `0 REG_UNONPOSIX` | `cd` | 1 | 0 | hit | 1, `ab\n_` (one LF) |
| lookahead | `0 {REG_ULOOKAHEAD REG_UNONPOSIX}` | `ab` | 1 | 0 | hit | 1, `_` |
| backref | `1 {REG_UBACKREF REG_UNONPOSIX}` | `abab ab` | 1 | E5 | E5 | 1, `_` |

The runtime messages start with `couldn't compile regular expression pattern:`
and use the suffixes below.

| Error | Suffix |
| --- | --- |
| E1 | `invalid escape \ sequence` |
| E2 | `parentheses () not balanced` |
| E3 | `brackets [] not balanced` |
| E4 | `invalid repetition count(s)` |
| E5 | `invalid backreference number` |

The commands and operator searched within the subject. The operator
returned false successfully for malformed patterns, including the literal
`"(abc"` control. A literal `"abc"` matched `"xabcx"`. The commands agreed
on the tested inline `(?i)` and `(?n)` flags. The explicit `-nocase` switch
in `lsearch -regexp -nocase {ABC} $pattern` and
`switch -regexp -nocase -- ABC $pattern …` failed at load with
`[invalid switch: "-nocase"][-nocase]`. The literal braced-list switch hit
for `(a|aa)` and raised E5 for `(ab)\1`, matching the separate-word form.
A literal backreference in `lsearch` also raised E5. A subject of exactly
255 `a` characters matched `^a{255}$`. The echo backend returned HTTP 200
for each successfully loaded rule.

**Simulator.** With the checked-in Tcl harness and Tcl 9.0.3, the full
rule ran including the subject-free `regexp -about`. The leftmost-longest
capture was `aa aa`. The simulator's `matches_regex` raised the Tcl
compile errors for malformed patterns, and Tcl `lsearch` and `switch`
accepted the backreference.

The simulator now models the measured command restrictions inside a
21.1.0.1 iRule handler. Its backreference check uses the regex parser's
compiled feature flags. The expression operator returns false when
compilation fails. The embedded Tcl 8.4 control and system Tcl 8.6 have
their own option availability.

## H1 — HTTP accessor and query behaviour

```tcl
when HTTP_REQUEST {
    set raw_uri [HTTP::uri]
    set raw_path [HTTP::path]
    set raw_query [HTTP::query]
    set a [catch {HTTP::uri -normalized} normalized_uri]
    set b [catch {HTTP::path -normalized} normalized_path]
    set c [catch {HTTP::query -normalized} normalized_query]
    set d [catch {URI::query $raw_uri mode} mode_value]
    set e [catch {URI::query $raw_uri blank} blank_value]
    set f [catch {URI::query $raw_uri missing} missing_value]
    log local0. [list tcl_lsp_probe H1 [HTTP::host] $raw_uri $raw_path $raw_query norm_uri $a $normalized_uri norm_path $b $normalized_path norm_query $c $normalized_query mode $d $mode_value blank $e $blank_value missing $f $missing_value]
}
```

Send these fixed request targets, substituting the lab virtual for the origin. Use `curl --http1.1 --path-as-is` and quote each full URL. To preserve a literal trailing question mark, set the request target explicitly with `--request-target '/probe/report?'`. An echo backend can separately report the target it received.

| Case | Request target | Record |
| --- | --- | --- |
| Plain | `/probe/report` | Getter baseline and absent query |
| Empty query | `/probe/report?` | Whether the URI or query getter preserves an explicit empty query |
| Path shape | `/probe//%7Ealice/file` | Slash and unreserved escape handling by each getter and the backend |
| Query policy | `/probe/report?mode=first&mode=second&blank=&note=a%26b&q=a+b` | Duplicate and empty selection, and changes to escapes, order and plus signs |
| Query containing a question mark | `/probe/a%3Fb?mode=one?two` | Component boundaries before and after normalization |
| Path parameter | `/probe/report;tag=lab?mode=one` | Whether the semicolon stays in the path |

If an option causes a rule-load rejection, use one getter with that option per follow-up rule. Record whether raw and normalized representations agree across repeated reads, and optionally repeat after a simple lab-only rewrite of path or query to establish which accessors see the update in the same handler. Preserve the echo backend’s raw response target separately from the iRule's view.

### Appliance result

`HTTP::host` returned `probe.example` throughout. All normalized reads and
`URI::query` calls completed successfully. Repeated raw and normalized reads
within a handler produced the same values. The six unmodified requests
reached the echo backend with exactly the original targets from the table
above, including the trailing `?`.

| Case | Raw path | Raw query | Normalized URI | Normalized path | Normalized query | `URI::query … mode` |
| --- | --- | --- | --- | --- | --- | --- |
| Plain | `/probe/report` | `{}` | `/probe/report` | `/probe/report` | `{}` | `{}` |
| Empty query | `/probe/report` | `{}` | `/probe/report?` | `/probe/report` | `{}` | `{}` |
| Path shape | `/probe//%7Ealice/file` | `{}` | `/probe/~alice/file` | `/probe/~alice/file` | `{}` | `{}` |
| Query policy | `/probe/report` | `mode=first&mode=second&blank=&note=a%26b&q=a+b` | `/probe/report?mode=first&mode=second&blank=&note=a%26b&q=a%20b` | `/probe/report` | `mode=first&mode=second&blank=&note=a%26b&q=a%20b` | `first` |
| Question mark | `/probe/a%3Fb` | `mode=one?two` | `/probe/a%3Fb?mode=one%3Ftwo` | `/probe/a%3Fb` | `mode=one%3Ftwo` | `one?two` |
| Path parameter | `/probe/report;tag=lab` | `mode=one` | `/probe/report;tag%3Dlab?mode=one` | `/probe/report;tag%3Dlab` | `mode=one` | `one` |

Raw `HTTP::uri` equalled the request target in every row. Both URI getters
distinguished an explicit empty query from an absent query. Both query
getters returned an empty string in either case. `URI::query` chose the
first duplicate `mode`. It returned the same empty string for `blank=`
and the absent `missing`. Normalization preserved query order, the
duplicates, and `%26`. It encoded the plus as `%20` and the literal
question mark within a query value as `%3F`. The semicolon remained
in both forms of the path.

In the rewrite control, setting the path to `/new//%7Euser` and the query
to `mode=changed+value` updated all six getters immediately. The raw and
echoed target was `/new//%7Euser?mode=changed+value`. The normalized
URI, path and query were `/new/~user?mode=changed%20value`, `/new/~user`,
and `mode=changed%20value`.

**Simulator.** The initial raw reads agreed for the six targets. The
`HTTP::uri -normalized` and `HTTP::path -normalized` mocks took the option
as a setter argument, returned empty values, and changed the next raw
reads to `-normalized`. `HTTP::query -normalized` returned the raw query,
including the plus in `q=a+b`.

The simulator regression now replays all six rows and the rewrite on
21.1.0.1. It checks that normalized reads preserve the raw target, that
the path setter preserves a trailing query separator, and that the named
query lookup selects the first duplicate value on 21.1. The normalization
mock implements the transformations exercised by these rows.

## S1 — Response commitment across handlers

Use two rules attached to the same virtual. Send one request to `/__tcl_lsp_respond`. Run a control where rule A logs and returns without responding. The late rule only observes state.

**Rule A**

```tcl
when HTTP_REQUEST priority 100 {
    if {[HTTP::path] ne "/__tcl_lsp_respond"} {
        return
    }
    log local0. [list tcl_lsp_probe S1 early_before [HTTP::has_responded]]
    HTTP::respond 200 content "lab probe"
    log local0. [list tcl_lsp_probe S1 early_after [HTTP::has_responded]]
    return
}
```

**Rule B**

```tcl
when HTTP_REQUEST priority 900 {
    log local0. [list tcl_lsp_probe S1 late [HTTP::has_responded]]
}
```

Record handler order, whether late executes, the return values, and whether the echo backend saw the request. Send a second ordinary GET on the same HTTP/1.1 connection if it stays open, and record whether the flag resets. If priorities are equal in a follow-up, record the attachment order and repeat with the order reversed before drawing a conclusion.

### Appliance result

With the two rules as shown, the ordered trace was A/100
`early_before 0 → early_after 1`, then B/900 `late 1`. The client got
HTTP 200 and `lab probe`. The echo backend received zero requests for
that marker. A second GET, `/ordinary`, on the same client connection
logged B `late 0` and reached the backend.

With `HTTP::respond` removed, A logged `0 → 0` and B still ran and
logged `0`. The marked request and the subsequent GET reached the same
backend connection. With both handlers at priority 500, attaching A then
B produced A `0 → 1` then B `1`. Attaching B then A produced B `0` then
A `0 → 1`. The client received the local response in both runs.

A follow-up that added `HTTP::header X-Probe` before B's flag read reached
B but failed at that header read with `Can't call after responding -
ERR_NOT_SUPPORTED (line 1)`. This reset the client connection. The
`HTTP::has_responded`-only handler completed successfully. A separate
`HTTP::respond -version 1.1 200 …` rule loaded but threw
`expected integer but got "-version"` at runtime.

**Simulator.** The flag values agreed with the appliance on the pure
flag check, the no-response control and the next request. The mock
also allowed B's additional header read after the response and logged
`late 1` for that version.

## S2 — Collection and release on one rule

Attach this alone. Send POST body `abcd` to `/__tcl_lsp_collect`, with a four-byte Content-Length and `Expect` disabled. Let the backend echo the body. Run once with the code as shown and once with `HTTP::release` uncommented. Use a client request timeout of five seconds for these lab runs.

```tcl
when HTTP_REQUEST {
    if {[HTTP::path] ne "/__tcl_lsp_collect"} {
        return
    }
    HTTP::collect 4
    log local0. [list tcl_lsp_probe S2 collect_requested 4]
}
when HTTP_REQUEST_DATA {
    log local0. [list tcl_lsp_probe S2 data [HTTP::payload length]]
    # HTTP::release
}
```

Record whether the event fired, the observed length, whether the backend got the body, and errors. Use a separate run for response-side collection with a known four-byte backend response. Track request and response records independently. Short-body, early-close, and explicit recollection behaviour deserve separate cases with bounded lab inputs, and can follow once the baseline agrees.

### Appliance result

| Side and control | Ordered iRule trace | Backend and client |
| --- | --- | --- |
| Request, implicit release | `HTTP_REQUEST: collect_requested 4` → `HTTP_REQUEST_DATA: data 4` | Backend received `abcd`, client got HTTP 200 and the echoed body record |
| Request, explicit release | Same two records, then `release_completed` | Backend received `abcd`, client got HTTP 200 and the echoed body record |
| Response, implicit release | `HTTP_RESPONSE: collect_requested 4` → `HTTP_RESPONSE_DATA: data 4` | Backend sent `abcd`, client got HTTP 200 with body `abcd` |
| Response, explicit release | Same two records, then `release_completed` | Backend sent `abcd`, client got HTTP 200 with body `abcd` |

Each rule ran alone at default priority 500. There was one data event
per collection and no Tcl error in the four runs. In this fixture the
four-byte payload was available in the data event. Returning from that
event implicitly released it when no collector was re-armed. Explicit
`HTTP::release` also completed successfully on both sides.

**Simulator.** Manually firing the request and request-data events with
four bytes of seeded request state yielded length 4. In the response
scenario, the orchestrator yielded length 4 from the supplied response
payload. Both explicit calls logged a release decision. These runs
used synthetic state and event dispatch as the source of the data
events, so wire forwarding and implicit release came from the live run.

The 21.1.0.1 test replay now dispatches the measured four-byte data event
from the collected buffer and checks that both release forms leave the
forwarded payload intact. Request and response pending state are separate.

## S3 — Competing collectors

Use the S2 request fixture, with a second rule whose `HTTP_REQUEST` handler calls `HTTP::collect 2` on the same target. Assign distinct priorities to the two handlers and reverse the priorities for a second run. Record command completion, data events, payload lengths, backend completion and errors. Keep an explicit release control from S2. One short run per ordering is enough to distinguish first-wins, last-wins, coexistence and error. [F5 HTTP collect](https://clouddocs.f5.com/api/irules/HTTP__collect.html)

### Appliance result

Each rule logged its `HTTP_REQUEST` call and its own `HTTP_REQUEST_DATA`
handler at the same priority. Both rules loaded in each order.

| Priority 100 → 900 | Collect results | Data event and outcome |
| --- | --- | --- |
| `2 → 4` | Both succeeded with an empty result | One event, both handlers read length 4 in priority order. The backend received `abcd` and the client got HTTP 200. |
| `4 → 2`, uncaught | First succeeded, second threw `ERR_ARG (line 1)` from `HTTP::collect 2` | No data handler ran. The client connection reset and the backend saw zero requests. |
| `4 → 2`, caught | First succeeded, second returned catch code 1 with the same `ERR_ARG` | One event, both handlers read length 4. The backend received `abcd` and the client got HTTP 200. |

The later rule could raise the threshold from 2 to 4. Lowering an
outstanding 4-byte collection to 2 failed and left the 4-byte collection
in place if caught. A follow-up sent `ab`, checked the event log, and
then sent `cd`. The two-byte-only control logged its data event at
length 2 before `cd` arrived. In both competing runs (catching the
error in the decreasing order), the first event appeared only after
`cd`, and both handlers logged length 4. All three backend requests
contained `abcd`. The single-rule explicit-release control in S2
also delivered all four bytes.

**Simulator.** Both call orders completed successfully. The mock stored
the last requested length, and both manually dispatched data handlers
read length 4 from the seeded request. The live `4 → 2` error was absent.

The current 21.1.0.1 replay distinguishes the two orders and both error
completion paths. BIGIP6042 uses the same observations for attached,
ordered handlers. The static proof covers the exact measured two- and
four-byte requests.

## S4 — Request lifetime, connection reuse and retry

1. Use two serial GETs on a single client connection. Have the first set a unique lab variable and the second log `info exists` and, when set, its value. Log the request marker and event name. Use a new connection as a control. Record `CLIENT_ACCEPTED`, `HTTP_REQUEST`, `LB_SELECTED`, `SERVER_CONNECTED`, and `HTTP_RESPONSE` if the virtual exposes them.
2. Repeat with and without a OneConnect profile. If the backend can expose a connection ID, include it next to the request marker. That separates arrival of a new transaction from selection, reuse, or detachment of a server connection. Optional HTTP/2 measurements should record stream identity and can follow the HTTP/1.1 baseline. [F5 OneConnect](https://clouddocs.f5.com/api/irules/ONECONNECT__detach.html)
3. In a separate run, give the echo backend a path that returns a fixed lab response. Save a benign GET request and run exactly one `HTTP::retry` per connection. Guard it with a counter initialized before the first request and incremented before retry. Record event re-entry, which request values persisted, and when `HTTP::has_responded` is true. Stop after one client request. This case is for validating state transitions rather than measuring throughput. [F5 HTTP retry](https://clouddocs.f5.com/api/irules/HTTP__retry.html)

### Appliance result

A request handler set `prior_marker` on `/first`. The next request on
the same client socket reported `info exists = 1` and the exact first
request's marker. A fresh client connection to `/second` reported
`0` and an empty value. This held both with and without the default
`oneconnect` profile. The backend used its observed server-side TCP
peer port as a connection ID.

| Run | Events per marked request | Backend connection |
| --- | --- | --- |
| Without OneConnect, first | `CLIENT_ACCEPTED → HTTP_REQUEST → LB_SELECTED → SERVER_CONNECTED → HTTP_RESPONSE` | New |
| Without OneConnect, second | `HTTP_REQUEST → HTTP_RESPONSE` | Same as first |
| Without OneConnect, fresh | `CLIENT_ACCEPTED → HTTP_REQUEST → LB_SELECTED → SERVER_CONNECTED → HTTP_RESPONSE` | Different |
| With OneConnect, first | `CLIENT_ACCEPTED → HTTP_REQUEST → LB_SELECTED → SERVER_CONNECTED → HTTP_RESPONSE` | New |
| With OneConnect, second | `HTTP_REQUEST → LB_SELECTED → HTTP_RESPONSE` | Same as first |
| With OneConnect, fresh | `CLIENT_ACCEPTED → HTTP_REQUEST → LB_SELECTED → SERVER_CONNECTED → HTTP_RESPONSE` | Different in this run |

OneConnect made a new selection on the second transaction even though
the same backend socket served it. On the fresh OneConnect control,
another TMM handled the request. The run did not test reuse across
different clients on the same TMM.

For the retry run, OneConnect was detached. A single GET to `/retry`
made the echo backend return 503 on the first attempt and 200 when that
marker was replayed. A rule at priority 500 initialised the counter in
`CLIENT_ACCEPTED`, saved `HTTP::request` on the first `HTTP_REQUEST`,
and incremented the counter before retrying in `HTTP_RESPONSE`.

- The first attempt logged `CLIENT_ACCEPTED → HTTP_REQUEST →
  LB_SELECTED → SERVER_CONNECTED → HTTP_RESPONSE (503)`.
- `HTTP::retry $saved` returned successfully with an empty result. The
  immediate `HTTP::has_responded` read still returned `0`.
- The replay logged `HTTP_REQUEST → LB_SELECTED → SERVER_CONNECTED →
  HTTP_RESPONSE (200)`. The counter remained `1`. The original marker,
  `/retry` URI, and saved request bytes were preserved. The backend saw
  two requests with the same marker on different server sockets. The
  client saw only HTTP 200.
- `HTTP::has_responded` also returned `0` in both attempts' request and
  response handlers. In the no-retry control, one backend request and the
  original HTTP 503 reached their respective destinations.

**Simulator.** Both sequential request scenarios reported
`info exists = 0` for the prior marker, and subsequent event handlers
reported missing request variables. The retry rule stopped at
`can't read "retries": no such variable` in `HTTP_REQUEST`, so it could
not exercise the replay. The simulator emitted `LB_SELECTED` and
`SERVER_CONNECTED` for the second request in both profile configurations.

The current 21.1.0.1 replay preserves the connection frame across serial
requests and the tested saved GET retry. Synthetic backend attachment
identifiers distinguish reuse from re-selection. A fixture supplies the
retry response status explicitly and the replay runs one retry.

## S5 — Scheduled callback scope

On the lab virtual, schedule one short one-shot `after` callback from a request. Have it record only `info exists` for a request marker and the outcome of a caught getter. Compare a callback while the echo request is still active with a callback after it finishes. Repeat once with explicit cancellation. Record whether the callback ran, which event or side context the getter had, and which request marker it saw. [F5 after](https://clouddocs.f5.com/api/irules/after.html)

### Appliance result

A priority-500 `HTTP_REQUEST` handler assigned `req_marker` from the
synthetic request header and scheduled one callback per client connection.
The client held the connection open through the observation window.

| Marker | Timing and event order | Callback values |
| --- | --- | --- |
| `after-active` | 50 ms callback with a delayed echo response. `schedule → callback → HTTP_RESPONSE` | `info exists = 1`, marker `after-active` |
| `after-finished` | 250 ms callback with an immediate echo response. `schedule → HTTP_RESPONSE → callback` | `info exists = 1`, marker `after-finished` |
| `after-cancel` | 250 ms callback cancelled in `HTTP_REQUEST`. `schedule → cancel → HTTP_RESPONSE` | `after info` returned no pending timers and no callback ran |

Both callbacks logged under the `HTTP_REQUEST` label, returned `1` from
`clientside`, and returned an empty string from `event info`. In both,
`catch {HTTP::uri} value` returned `1` with `No HTTP header is cached -
ERR_NOT_SUPPORTED (line 1)` from `HTTP::uri`. The variable and client-side
context survived the timer boundary. Access to the cached request header
did not, even before the backend responded. All three requests got an
HTTP 200 echo.

**Simulator.** The orchestrated request runs reached the schedule site.
The timer callbacks did not run as part of the orchestrator's HTTP
event chain, and the mock response handler failed to find `req_marker`.
The orchestrated runs therefore did not reproduce HTTP getter context
inside a live scheduled callback.

The current replay uses explicit virtual-time steps. The fixture can
place the callback on either side of `HTTP_RESPONSE` and check cancellation
and connection reset with the same rule. The callback keeps the original
client-side context and reads the live connection variables.

## S6 — Data-group selection and ordering

Create a test string data group with the keys `/probe/` and `/probe/detail/` and distinct marker values. Use `/probe/detail/item` as input. Compare `class match -value` with `starts_with`, the search form with the operand on its documented side, and a manual longest-literal-prefix walk. Repeat with the records inserted in reverse order and include an unmatched path control. Record the value chosen by each operation and the order returned by `class get`. This determines when a lint can recommend replacing a sorted scan with a direct lookup while preserving route selection. [F5 class](https://clouddocs.f5.com/api/irules/class.html)

### Appliance result

Both internal string groups were created empty. Records were added in
separate calls in the indicated order. Each group was tested with its own
priority-500 rule. All `class` calls succeeded and the echo backend saw
each of the six requests.

| Insertion order | Input | `class match -value $item starts_with $group` | `class search -value $group starts_with $item` | Manual longest prefix |
| --- | --- | --- | --- | --- |
| Short, long | `/probe/detail/item` | `long` | `{}` | `long` |
| Long, short | `/probe/detail/item` | `long` | `{}` | `long` |
| Short, long | `/probe/` | `short` | `short` | `short` |
| Long, short | `/probe/` | `short` | `long` | `short` |
| Either | `/control` | `{}` | `{}` | `{}` |

`class get` returned `{{/probe/ short} {/probe/detail/ long}}` for
short-first and `{{/probe/detail/ long} {/probe/ short}}` for long-first
on every request in this fixture. This records the order observed in
those groups. `class match` tested whether a configured key was the
prefix of the input and chose the longest eligible key. `class search`
tested whether the input was a prefix of a configured key and changed
its selected value with the ordering in the `/probe/` control. For a
scan whose policy is longest literal prefix and whose miss value is an
empty string, the corresponding direct operation in this example is
`class match -value … starts_with`.

**Simulator.** The rule reached `class get` and failed with `unknown class
subcommand "get"`. The preceding caught `class search` call was also
unsupported by the mock, so the live enumeration and selection
comparison could not be replayed end to end.

The current replay covers `class get`, `class match -value` and
`class search -value` for the measured string groups. Its tests verify
both record orders and the empty miss value.

## Follow-up measurements

- **Rule storage limit.** Use otherwise identical rules padded to 65,518,
  65,519, 65,520 and 65,521 characters with an inert braced data value or comments.
  Record the load result and the text read back from the appliance. Repeat
  at the boundary with a multibyte BMP character, a supplementary character,
  and leading or trailing blank lines in the body. This determines what the
  device counts and whether the wrapper or stored whitespace contributes.
  F5's article describes a 65,520-character limit and shows a storage
  error with `max:65520`. Use the appliance rows to establish how that
  limit applies to the submitted and stored source. [F5 K9204](https://my.f5.com/manage/s/article/K9204)
  Record whether the rule was loaded through tmsh, REST, or the GUI. For
  each Unicode variant, first submit a short control with the same character.
  Record a parser error separately from a storage limit and save the exact
  read-back bytes. F5 documents different Unicode handling across these
  interfaces. [F5 K000163014](https://my.f5.com/manage/s/article/K000163014)
- **Expression math functions.** Load one small rule per function with
  one call to `abs`, `double`, `int`, `rand`, `round`, `srand`,
  `wide`, or `sin` with its documented Tcl arity. Record load and
  runtime separately, then repeat the accepted set as a condition or inside
  a command substitution if the form affects the load result. Include a
  nonexistent function as a load-error control and run the same calls on
  stock Tcl 8.4. F5's Agility lab uses `int` and `rand` in
  `CLIENT_ACCEPTED`, and another DevCentral example uses `double` in
  `HTTP_RESPONSE`. An earlier appliance test rejected an unknown function
  at load. Repeat that control alongside the known stock Tcl functions to
  establish the target function set. [Parser measurements](bigip-irule-parser-measurements.md#6-other-divergences) · [F5 Agility lab](https://github.com/f5devcentral/f5-agility-labs-cert/blob/d0451b6281d29f15a49f9a7066dad26e411fb883/docs/class8/module03/lab1.rst) · [F5 HTTP timing example](https://github.com/f5devcentral/f5-bd-sre-demo/blob/6bc0c2d266c3ed9902d8f0c051ba6bff142b3f47/sre-usecases/03-observability-for-targeted-canary-with-ELK%E2%80%A9/iRules)

  The stock Tcl 8.4.6 control accepted all eight listed functions. It
  accepted the definition of a procedure containing the nonexistent
  function and reported `unknown math function` when the procedure ran.
  The control used the tagged interpreter sources with a local fix for
  two shell quotes in the old configure script. [Tcl 8.4.6 sources](https://github.com/tcltk/tcl/commit/bf3eeadcf5c24c56e019e7fe8b20244da6cb05ee)
- **Query extraction.** For the existing H1 targets compare the complete
  query strings returned by `URI::query [HTTP::uri]`, `HTTP::query`,
  `URI::query [HTTP::uri -normalized]` and `HTTP::query -normalized`.
  Include the absent and empty query controls, path parameters and the
  existing setters. Compare named values separately so parameter selection,
  decoding and full-query extraction have independent observations.
  [F5 URI::query](https://clouddocs.f5.com/api/irules/URI__query.html)
- **Literal regex and string operators.** Compare R1's `matches_regex`
  results with `contains` for `abc`, `starts_with` for `^abc`,
  `ends_with` for `abc$`, and `equals` for `^abc$`. Try `abc`,
  `xabc`, `abcx`, the empty string, `ABC`, and values with one leading
  or trailing newline. Repeat the equality case with an escaped regex
  dot and a literal dot in the string operator. Record both booleans and
  any load or evaluation errors. As controls, use `(?i)abc` and
  `(?n)^abc$` on the uppercase and newline subjects. Also compare
  `^/api/health$|^/api/` with `starts_with {/api/}` on `/api/health`,
  `/api/v2`, `/api`, and `/other`. Compare `^(?:ab){2}c$` with
  `equals {ababc}` on `ababc`, `abc`, `abababc`, and the empty string.
- **Regex event timing.** On the isolated R1 virtual, compare an empty
  `HTTP_REQUEST` control and one rule per operation. Measure a boolean
  `regexp` prefix match, `regexp -inline` with the same subject and
  two captures, a boolean `matches_regex` prefix match, and
  `starts_with` for the same prefix. Use the literal prefix `^/api/`,
  the capture pattern `^(/api/)([a-z]+)$`, and `/api/health`.
  In a separate run, compare the stock Tcl single and nested repeat
  controls on the same short matching strings of eight and sixteen `x`
  characters. Keep each pattern and subject fixed within its run. Verify
  the result in an untimed run, then remove per-request logging from the
  timed runs. Use the same virtual, profiles, offered request rate and
  connection policy for each rule. Record the first event separately from
  several equally sized warm batches. Save the `HTTP_REQUEST` invocation
  count and available timing counters, their units, and the TMM build.
  Use idle-control runs to record the background variation. These event
  timings can compare the tested forms and do not measure internal matcher
  steps. [F5 iRule timing](https://clouddocs.f5.com/api/irules/timing.html)
- **Request target forms in data-group matches.** Use S6's literal path
  prefixes and compare `class match … starts_with` with the raw and
  normalized URI and path getters. Record the same route requested in
  origin form and absolute form, using the lab virtual and the echo
  backend. Record the request target read by the appliance and both match
  results. Component advice is limited to origin-form requests until
  these observations establish any broader equivalence.
- **Collection boundaries.** With the existing S2/S3 echo fixture measure
  equal thresholds and one additional decreasing pair, then a known short
  payload and one explicit re-arm inside a data handler. Record successful
  completion, the observed payload bytes on each side, and which ordered
  handlers ran. Keep the single-threshold and caught error controls.
  [F5 HTTP::collect](https://clouddocs.f5.com/api/irules/HTTP__collect.html)
- **Duplicate header reads.** In separate request and response handlers, insert
  two values with the same header name and different letter case. Record the
  results of the explicit `HTTP::header value` form, shorthand read, and
  `HTTP::header values` for both sides, plus a missing-header control.
  The command reference documents that a single-value read selects the last
  occurrence. [F5 HTTP::header](https://clouddocs.f5.com/api/irules/HTTP__header.html)
- **HTTP/2 stream and variable lifetime.** On one client connection, run
  two marked streams against the echo backend. Hold stream A's response
  until stream B enters `HTTP_REQUEST`. On A, set one scalar marker and one
  array entry. On B, record whether A's values are visible before B assigns
  its own marker. In both response handlers record the stream ID, request
  marker, visible scalar and array entry, and the result of a caught cached
  request-header read. Compare serial streams on the same connection, the
  existing HTTP/1.1 fixture, and a fresh HTTP/2 connection. Record whether
  HTTP/2 is enabled on either side of the virtual.
  [F5 HTTP2::stream](https://clouddocs.f5.com/api/irules/HTTP2__stream.html)
- **One-reselection and retry controls.** Keep S4's guarded one-retry rule
  and repeat it with OneConnect, logging the same marker and both server
  attachment IDs. In a separate run, use two lab pool members and request
  one `LB::reselect` from `LB_FAILED`, with a guard set before the command.
  Record the ordered events, selected members, connection-local counter,
  whether a request reached each backend, and the client result. Compare
  the no-action control and log caught command errors with their event.
  [F5 LB::reselect](https://clouddocs.f5.com/api/irules/LB__reselect.html)
- **Timer across the next request.** For S5, let the first response finish
  and have a second marked request enter on the same connection before the
  first request's one-shot timer runs. In the callback record the captured
  scheduled marker, the current scalar marker, the cached request-header
  result, and the outcome of reading `HTTP::has_responded`. Run a control
  with no second request and one with the client connection closed before
  the callback. Use the markers and event order to classify each trace.
  [F5 after](https://clouddocs.f5.com/api/irules/after.html)

## Record one observation per case and configuration

```text
Case:
TMOS version and build:
LTM or GTM, platform, profiles, protocol:
Rules and priorities:
Load result:
Request markers and ordered event trace:
Command results or exact error text:
Backend observation:
Repeat or control result:
```

The highest-value comparisons are cases that differ by just one factor. Save partial or rejected runs as such. Stable command results and event ordering make useful simulator fixtures. Wall-clock comparisons need a separate controlled benchmark.
