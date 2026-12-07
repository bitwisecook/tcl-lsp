# BIG-IP 21.x appliance confirmation

Run this checklist on BIG-IP 21.x using an isolated test virtual and an echo backend with synthetic requests. Use only the listed short regex inputs and a fixed four-byte request body. Capture scalar values and request markers in the logs. Record the exact TMOS minor version and build, platform or VE, LTM/GTM context, attached profiles and rule priorities, and whether the run is HTTP/1.1 or HTTP/2. Keep the appliance trace and the simulator's result as separate evidence for the same case. [Analysis design](tcl-regex-and-irules-analysis.md)

All appliance observations below are pending. Start with R1, H1, S1 and S2. The remaining cases target behaviour that depends on multiple events, profiles, or transport contexts. Return one result for each case with the configuration, observed behaviour and control result. Mark any case blocked by an unavailable profile, command or appliance capability and include the exact error.

| ID | Question | Status |
| --- | --- | --- |
| R1 | Do the regex commands and the expression operator agree on search, syntax and flags? | Pending |
| H1 | What values do the raw and normalized request accessors return? | Pending |
| S1 | When is a local response visible to another handler, and what continues after the first handler returns? | Pending |
| S2 | When does collection make payload available, and when does it release? | Pending |
| S3 | Which collection request wins when two rules compete? | Pending |
| S4 | What lifetime do request variables and server attachments have across requests and retries? | Pending |
| S5 | What context survives into a scheduled callback? | Pending |
| S6 | What data-group match precedence and enumeration order are observable? | Pending |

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

## S3 — Competing collectors

Use the S2 request fixture, with a second rule whose `HTTP_REQUEST` handler calls `HTTP::collect 2` on the same target. Assign distinct priorities to the two handlers and reverse the priorities for a second run. Record command completion, data events, payload lengths, backend completion and errors. Keep an explicit release control from S2. One short run per ordering is enough to distinguish first-wins, last-wins, coexistence and error. [F5 HTTP collect](https://clouddocs.f5.com/api/irules/HTTP__collect.html)

## S4 — Request lifetime, connection reuse and retry

1. Use two serial GETs on a single client connection. Have the first set a unique lab variable and the second log `info exists` and, when set, its value. Log the request marker and event name. Use a new connection as a control. Record `CLIENT_ACCEPTED`, `HTTP_REQUEST`, `LB_SELECTED`, `SERVER_CONNECTED`, and `HTTP_RESPONSE` if the virtual exposes them.
2. Repeat with and without a OneConnect profile. If the backend can expose a connection ID, include it next to the request marker. That separates arrival of a new transaction from selection, reuse, or detachment of a server connection. Optional HTTP/2 measurements should record stream identity and can follow the HTTP/1.1 baseline. [F5 OneConnect](https://clouddocs.f5.com/api/irules/ONECONNECT__detach.html)
3. In a separate run, give the echo backend a path that returns a fixed lab response. Save a benign GET request and run exactly one `HTTP::retry` per connection. Guard it with a counter initialized before the first request and incremented before retry. Record event re-entry, which request values persisted, and when `HTTP::has_responded` is true. Stop after one client request. This case is for validating state transitions rather than measuring throughput. [F5 HTTP retry](https://clouddocs.f5.com/api/irules/HTTP__retry.html)

## S5 — Scheduled callback scope

On the lab virtual, schedule one short one-shot `after` callback from a request. Have it record only `info exists` for a request marker and the outcome of a caught getter. Compare a callback while the echo request is still active with a callback after it finishes. Repeat once with explicit cancellation. Record whether the callback ran, which event or side context the getter had, and which request marker it saw. [F5 after](https://clouddocs.f5.com/api/irules/after.html)

## S6 — Data-group selection and ordering

Create a test string data group with the keys `/probe/` and `/probe/detail/` and distinct marker values. Use `/probe/detail/item` as input. Compare `class match -value` with `starts_with`, the equivalent search form with the operand on its documented side, and a manual longest-literal-prefix walk. Repeat with the records inserted in reverse order and include an unmatched path control. Record the value chosen by each operation and the order returned by `class get`. This determines when a lint can recommend replacing a sorted scan with a direct lookup while preserving route selection. [F5 class](https://clouddocs.f5.com/api/irules/class.html)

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
