# BIG-IP 21 and TMM follow-up results

Results for every case in the [follow-up runbook](bigip-21-follow-up-runbook.md) (as of `ca8c5bb`). The open comparisons that the
runbook lists after that run were measured on 2026-12-08; see [2026-12-08 follow-up comparisons](#2026-12-08-follow-up-comparisons).
Every case has an [evidence record](#evidence-records) in the runbook's evidence format.

**Platform** (all cases): BIG-IP VE 21.1.0.1 build 0.0.26 (`Sequence: 21.1.0.1-0.0.26.0`), 4 TMM threads
(`TMM::cmp_count` = 4), LTM + APM + ASM provisioned (GTM, AFM, AVR not provisioned). Clients and echo backends ran on a
Linux host on the same /24 (Python 3.14 raw sockets / `h2`, curl). HTTP/1.1 unless stated. Run on 2026-12-07 in four
parallel lab slots, each with its own virtuals, pools, rules, ports and log tag; objects were temporary and removed
afterwards. Rule bodies, raw requests and raw traces are kept with the run notes. Each case below gives the minimal
rule, exact input, load result, ordered trace and control as the runbook asks; the repeat count is in each case.

## Status

| ID | Status | Headline |
|---|---|---|
| LOAD-1 | measured (merge file, REST, `tmsh create`, GUI) | Limit is mcpd's `max:65520` on the stored definition, counted in UTF-8 bytes after leading whitespace is stripped. Merge/REST: 65,518–65,521 accepted with a leading-newline template, the first stored byte over 65,520 is rejected. Non-ASCII 2-/3-byte characters (`é`, `ü`, `§`, `中`) are rejected at load even in short rules (`braces are required around the expression`); 4-byte `🙂` is accepted. The GUI stores non-ASCII as HTML numeric entities (`&#233;`, `&#128578;&#56898;`). `tmsh create` re-serialises the text (+3 bytes, comments lost). |
| LOAD-2 | measured | All rules load; unknown functions fail only at evaluation with `unknown math function "NAME"`. Present: `abs double int rand round srand wide`. Absent: `sin ceil floor sqrt min max` (stock 8.4 has `sin ceil floor sqrt`). |
| RE-1 | measured | Every proposed string-operator rewrite agrees with the regex on all subjects, including newline subjects (`$` does not match before a trailing newline). Controls `(?i)`, `abc\|def` differ; `(?n)` is line-anchored. |
| RE-2 | measured (literal subjects, and live `HTTP::host` on HTTP/1.1 and HTTP/2) | Unescaped `.` matches any character; an unescaped `[2001:db8::1]` is a character class. `regexp` and `matches_regex` agree on every row (252 live-getter evaluations). Any host with a port, upper-case label or trailing dot fails the anchored FQDN patterns. |
| RE-3 | measured | Bare `matches` is glob matching (`matches_glob`), and binds tighter than `and`/`or`. |
| PERF-1 | measured (cumulative all-TMM counters only) | Cold first run 52k–293k cycles; warm medians: empty 3.3k, operations 13k–41k; batch spread 3–7× exceeds the differences between `starts_with`, `matches_regex` and `regexp`; `regexp -inline` was highest in both runs. |
| HTTP-1 | measured | `HTTP::query` is empty for `/lab` and `/lab?`; `URI::query <uri> k` returns the first duplicate and does not decode; empty value, valueless key and missing key all return the empty string. |
| HTTP-2 | measured | Raw `HTTP::path` keeps `;v=1`, `%2f`, `/./`, `//`; `-normalized` decodes `%2f` and collapses dot and double slashes. In absolute form `HTTP::uri` is the full URL. Setters mutate only their own component. |
| HTTP-3 | measured (HTTP/1.1 and HTTP/2 `:authority`) | `HTTP::host` is the Host header verbatim (case, port, trailing dot, brackets). Over HTTP/2, `HTTP::host` = `HTTP::header value Host` = backend `Host` = `:authority`, byte for byte; with a conflicting `host` header, `host` wins and is what the backend gets. Duplicates: `value`/shorthand return the last, `values` all in order, `count` 2; `insert` appends. |
| STATE-1 | measured | Lower priority number runs first, then attachment order. After `HTTP::respond`/`redirect` a later handler gets `has_responded` 1 and header/path/uri reads throw `Can't call after responding - ERR_NOT_SUPPORTED`; no backend request, no `HTTP_RESPONSE`. |
| STATE-2 | measured | Only an increasing threshold re-arms (`2 → 4`); `4 → 4`, `4 → 3`, `4 → 2` throw `ERR_ARG` and the original collection continues. |
| STATE-3 | measured, real overlap achieved | Concurrent streams are isolated (separate server connections); a later stream that reuses a finished stream's server connection sees its variables. Server-side HTTP/2 (`httprouter`) gives every stream fresh state. `has_responded` is per stream. |
| STATE-4 | measured | `HTTP::retry` always opens a new server connection; OneConnect reuses pooled connections across client connections on one TMM. Bare `LB::reselect` re-picks the dead member; `LB::reselect pool …` reaches the live member. |
| STATE-5 | measured (close-with-timer row: 3 reps) | The `after` callback sees the *current* request marker, never the cached headers (`No HTTP header is cached`), and never runs if the client closes first; `after cancel` works. |
| STATE-6 | measured | `table lookup` refreshes the idle timer, `-notouch` does not; lifetime is enforced regardless; entries are visible across connections and all 4 TMMs; subtables behave the same. |
| STATE-7 | measured | `RULE_INIT` runs once per TMM (4×) at load; HTTP commands load with a warning and fail at run time (`Invalid context`); `HTTP::respond`, `TCP::collect`, `TCP::payload` fail with `Operation not supported`; the `set` control succeeds. |
| STATE-8 | measured | `TCP::collect 4` gives one `CLIENT_DATA` with `abcd`; the server connection opens only after it; implicit release at event end; the same holds on the server side. |
| GROUP-1 | measured (internal ×2, external) | `class match … starts_with` returns the longest matching record regardless of order; `class search` is the reverse direction and its name result depends on enumeration order; empty-value record is a hit with empty `-value`; `class names` + `lsearch -exact` agrees with `class match … equals`. |
| PERF-2 | measured (same counter caveats as PERF-1) | Double decode vs reuse and `class names`+`lsearch` vs `class match` differences are within batch spread on this VE. |
| SCOPE-1 | GTM measured (GTM provisioned for the run); second build unavailable (only the 21.1.0.1 image is available and the lab has no download access) | In a `gtm rule` on a wide IP, in `DNS_REQUEST` and `LB_SELECTED`: every expression loads (including `sin`, `abs()`, unknown and `set` functions); evaluation matches LTM exactly (`unknown math function "sin"`, `too few arguments for math function`). `regexp`/`matches_regex` agree. `DNS::question name` fails in `LB_SELECTED` (`DNS commmand not allowed outside DNS events.`); `DNS::rrname` works in both. A `gtm rule` merged while GTM is unprovisioned is stored silently and appears once GTM is provisioned. LTM `DNS_REQUEST` rows match too. |

**TMM restarts during the run.** TMM restarted around 13:07–13:09 (appliance time) while three slots were active
(a STATE-5 timer row, oversized LOAD-1 rule loads, and the first PERF load); one core was written. Only the fact is
recorded; the affected rows were re-run afterwards. A follow-up pass with GTM provisioned (no restarts) closed the
remaining gaps; its results are the addendum sections after RE-2, HTTP-3, STATE-5 and SCOPE-1.

## Evidence records

Each row gives the four F5 evidence fields from the runbook's
[Evidence and cleanup](bigip-21-follow-up-runbook.md#evidence-and-cleanup) section for one case: **context**,
**build**, **observed fact** and **provenance**. The case section holds the exact rule, input, ordered trace and
control. The row says what was observed, whether it was load or execution, and where the raw record is. Every build
is BIG-IP VE 21.1.0.1 build 0.0.26 (`show sys version`: Version 21.1.0.1, Build 0.0.26, 4 TMM threads). Every
context is the TMM iRule context (`TmmIRule`) on LTM unless the row says otherwise. Host Tcl results are labelled
**host evidence** and are not BIG-IP observations.

### Where the raw records are

The 2026-12-07 run kept its client-side notes outside the repository. The `<run-notes>`, `raw/…` and `slotN/…` paths
cited in the case sections were not retained, and they are not reproduced here. The appliance-side record of that
run was extracted on 2026-12-08 from the appliance's own logs, in
[`2026-12-07-run/`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/):

- [`appliance-ltm-2026-12-07.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/appliance-ltm-2026-12-07.txt)
  contains the `/var/log/ltm` lines from 12:00–15:59 appliance time (PST) that name a `bnc*` object or carry a slot
  tag. It also contains the RST lines for the run's `192.168.9.24:199xx` virtuals and the TMM restart and
  log-throttling notices. Slot tags are `FU1|` (slot 1), `FU2|` (slot 2), `FU3|` (slot 3) and `FU4|` (slot 4). The
  extract holds 52 `Cumulative log rate exceeded! Throttling all non-debug logs` notices and 77
  `Per-invocation log rate exceeded` notices between 13:08 and 15:28. A trace line missing from it is therefore not
  evidence that the event did not happen.
- [`appliance-audit-2026-12-07.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/appliance-audit-2026-12-07.txt)
  contains every mcpd and tmsh AUDIT line naming a `bnc*` object: each create, modify, merge and delete, including
  rule bodies. [`audit-create-delete-summary.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/audit-create-delete-summary.txt)
  derives the created and deleted names from it.
- [`appliance-gtm-2026-12-07.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/appliance-gtm-2026-12-07.txt)
  contains the `/var/log/gtm` lines naming a `bnc*` object, for the SCOPE-1 addendum.
- [`saved-config-check-20261208.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/saved-config-check-20261208.txt)
  and [`residue-check-20261208.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/residue-check-20261208.txt)
  are described in [Cleanup and E4 status of the 2026-12-07 run](#cleanup-and-e4-status-of-the-2026-12-07-run).

The 2026-12-08 comparisons keep complete transcripts under
[`results/bigip-21-follow-up/`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/). Each transcript holds
the inventory, the initial state, every tmsh command and its output, the probe's `/var/log/ltm` lines, the client and
backend observations, the teardown, the absence proofs and the restored state. The exact loaded objects are under
[`irules/bigip-21-follow-up/`](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/) and the drivers are under
[`lib/fu21/`](../../../scripts/dev/bigip-probes/lib/fu21/).

### Cleanup and E4 status of the 2026-12-07 run

Every row of the 2026-12-07 run is `e4_conforming: false`:

- The run created `bnc*` objects, not `__tcl_lsp_probe_*` objects.
- No collision check, exit trap or absence proof was recorded.
- The initial state was not recorded.
- The saved configuration was changed. The audit log records 25 `save` commands on 2026-12-07: 15 ×
  `save / sys config partitions all` (13:02:23–13:04:35), 9 × `save sys config gtm-only partitions all`
  (13:50–14:47) and one `save sys config file bnc8_scf no-passphrase` (15:28:08). These are listed in
  [`saved-config-check-20261208.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/saved-config-check-20261208.txt).

The traffic rows attached rules to the `bnc*` test virtuals named in each section. That is the expected deviation for
traffic evidence; the reason is that the handler only runs on a virtual.

**Restored state.** The audit extract records creates for 268 `bnc*` names and explicit deletes for 264. The four
names without an explicit delete are iApp `.app` folders and the service inside one. On 2026-12-08 the running
configuration held no object matching `bnc[0-9]` in any LTM, GTM, iApp, `cli script`, iCall or folder listing
([`residue-check-20261208.txt`](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/2026-12-07-run/residue-check-20261208.txt)).
The saved configuration was last written at 2026-12-07 13:04:35 PST and still holds 48 top-level `bnc*` objects: 34
rules, 5 pools, 4 virtuals, 2 internal and 1 external data groups, a OneConnect profile and a data-group file. A
configuration reload or reboot would therefore bring them back. This has not been corrected, because saving the
configuration now would also persist objects that belong to other lab users.

### 2026-12-07 run

| ID | Context | Build | Observed fact | Provenance |
|---|---|---|---|---|
| LOAD-1 | Rule storage only: `bnc1_x` and `bnc0_gui_*`, never attached or executed. Surfaces: `load sys config merge file`, iControl REST `POST /mgmt/tm/ltm/rule`, `tmsh create`, and the TMUI create form in Chrome | 21.1.0.1 build 0.0.26 | **Load**. Stored definitions over `max:65520` UTF-8 bytes (after leading whitespace is stripped) are rejected with `01070712:3`. Bodies over 65,535 characters get a separate transport rejection, `01020057:3`. 2- and 3-byte UTF-8 characters are rejected at load and 4-byte ones are accepted. The GUI stores non-ASCII as numeric entities; `tmsh create` reserialises (+3 bytes). | LOAD-1, [§LOAD-1](#load-1-rule-source-size-limit-and-unicode-storage). Raw: audit extract (`bnc1_x`, `bnc0_gui_*` creates and errors) and ltm extract (`01070712`, `01020057`). Padded bodies: unretained `raw/LOAD-1-bodies/`. E4: no |
| LOAD-2 | `CLIENT_ACCEPTED` on `bnc1_vs` 192.168.9.24:19921 (`tcp`, `http`, no pool), one rule per expression. **Host evidence:** tclsh 8.4.20 on macOS | 21.1.0.1 build 0.0.26; host 8.4.20 | **Load and execution**. All 29 rules load. `sin ceil floor sqrt min max` fail at evaluation with `unknown math function "NAME"`. `abs double int rand round srand wide` evaluate. | LOAD-2, [§LOAD-2](#load-2-math-function-lookup-vs-evaluation). Raw: ltm extract `FU1|` lines. Client: unretained `raw/l2a_raw.json`, `raw/l2b_raw.json`, `raw/LOAD-2-tclsh84.txt`. E4: no (traffic, attached) |
| RE-1 | `CLIENT_ACCEPTED` on `bnc1_vs` (`tcp`, `http`, no pool), one rule per expression | 21.1.0.1 build 0.0.26 | **Execution**. Each proposed string-operator rewrite matched its regex on every subject, including newline subjects. `(?i)` and `abc\|def` differ, and `(?n)` is line-anchored. | RE-1, [§RE-1](#re-1-regex-vs-string-operator-equivalence). Raw: ltm extract `FU1|` lines. E4: no (traffic) |
| RE-2 | As RE-1. The addendum uses `HTTP_REQUEST` on `bnc1_vs1` (HTTP/1.1, `tcp`, `http`) and on `bnc1_vs` (`tcp`, `clientssl`, `http`, `http2`) | 21.1.0.1 build 0.0.26 | **Execution**. An unescaped `.` matches any character, and an unescaped `[2001:db8::1]` is a character class. `regexp` and `matches_regex` agree on 252 live-getter evaluations. | RE-2, [§RE-2](#re-2-regex-address--hostname-controls), [addendum](#re-2-addendum--getter-based-rows-on-live-httphost-slot-1). Raw: ltm extract `FU1|` and `FU1|R|` lines. Unretained `raw/HTTP-3-H2.txt`. E4: no (traffic) |
| RE-3 | As RE-1 | 21.1.0.1 build 0.0.26 | **Load and execution**. Bare `matches` is glob matching and binds tighter than `and`/`or`. | RE-3, [§RE-3](#re-3-bare-matches-semantics-and-precedence). Raw: ltm extract `FU1|` lines. E4: no (traffic). The equality tier is in [RE-3 equality tier](#re-3-equality-tier-2026-12-08) |
| PERF-1 | `HTTP_REQUEST` on `bnc4_vs` 192.168.9.24:19924 (`tcp`, `http`, no pool). Measured rule at priority 500 with rule-level `timing on`; responder at priority 900 | 21.1.0.1 build 0.0.26 | **Execution counters**. `CPU Cycles on Executing` (Average) for `HTTP_REQUEST`, aggregated over 4 TMMs, from `tmsh show ltm rule … raw` after a reset per batch. Warm medians: empty 3.3k, operations 13k–41k cycles. Batch spread is 3–7×. | PERF-1, [§PERF-1](#perf-1--tmm-regex-event-timing-slot-4). The raw counter rows are in the section. Raw: ltm extract `FU4|` lines (tracing check only). E4: no (traffic) |
| HTTP-1 | `HTTP_REQUEST` on `bnc2_vs` 192.168.9.24:19922 (`tcp`, `http`, SNAT automap, echo pool dev:19962), HTTP/1.1 both sides | 21.1.0.1 build 0.0.26 | **Execution**. Query getters on seven targets, before and after `HTTP::query`. | HTTP-1, [§HTTP-1](#http-1--whole-query-vs-named-extraction). Raw: ltm extract `FU2|` lines. Unretained `raw/HTTP-1.txt`. E4: no (traffic) |
| HTTP-2 | As HTTP-1 | 21.1.0.1 build 0.0.26 | **Execution**. Raw and `-normalized` path, URI and query on five targets and the absolute form; the setters' scope. | HTTP-2, [§HTTP-2](#http-2--path-boundaries-normalization-snapshots). Raw: ltm extract `FU2|` lines. Unretained `raw/HTTP-2.txt`. E4: no (traffic) |
| HTTP-3 | As HTTP-1, in `HTTP_REQUEST` and `HTTP_RESPONSE`. The addendum uses `bnc1_vs` with client-side HTTP/2 | 21.1.0.1 build 0.0.26 | **Execution**. `HTTP::host` is the Host header verbatim, and over HTTP/2 it is `:authority`. Duplicate headers: `value` gives the last, `values` gives all and `count` gives 2. | HTTP-3, [§HTTP-3](#http-3--authority-and-duplicate-headers), [addendum](#http-3-addendum--http2-authority-comparison-slot-1). Raw: ltm extract `FU2|` and `FU1|` lines. Unretained `raw/HTTP-3*.txt`. E4: no (traffic) |
| STATE-1 | `HTTP_REQUEST` handlers in two rules on `bnc3_vs` 192.168.9.24:19923 (`tcp`, `http`, SNAT automap, echo pool), with the priorities and attachment orders listed in the section | 21.1.0.1 build 0.0.26 | **Execution**. After `HTTP::respond` or `redirect`, a later handler sees `has_responded` 1 and its reads throw `ERR_NOT_SUPPORTED`. A path read in `HTTP_RESPONSE` is a load rejection. | STATE-1, [§STATE-1](#state-1--response-commitment-and-cached-headers-across-handlers-slot-3). Raw: ltm extract `FU3|` lines. Unretained `raw/STATE-1*.txt`. E4: no (traffic) |
| STATE-2 | `HTTP_REQUEST`/`HTTP_RESPONSE` and the data events on `bnc3_vs` | 21.1.0.1 build 0.0.26 | **Execution**. Only an increasing `HTTP::collect` threshold re-arms. Equal or decreasing thresholds throw `ERR_ARG`. | STATE-2, [§STATE-2](#state-2--http-collection-thresholds-and-generations-slot-3). Raw: ltm extract `FU3|` lines. E4: no (traffic) |
| STATE-3 | `bnc4_vs` (client HTTP/2 over TLS, server HTTP/1.1) and `bnc4_vs2` (HTTP/2 both sides with `httprouter`) | 21.1.0.1 build 0.0.26 | **Load and execution**. Concurrent streams are isolated. Over a server-side HTTP/1.1 connection, a reused stream context carries the previous stream's variables. | STATE-3, [§STATE-3](#state-3--concurrent-http2-streams-slot-4). Raw: ltm extract `FU4|S3|` lines. E4: no (traffic). Stream identities: [STATE-3 stream IDs](#state-3-stream-ids-2026-12-08) |
| STATE-4 | `bnc4_vs` (`tcp`, `http`, ± OneConnect `bnc4_oc`) and `bnc4_vs2` (`LB_FAILED`) | 21.1.0.1 build 0.0.26 | **Execution**. `HTTP::retry` opens a new server connection. Bare `LB::reselect` re-picks the dead member; `LB::reselect pool …` reaches the live one. | STATE-4, [§STATE-4](#state-4--selection-attachment-retry-and-reselection-slot-4). Raw: ltm extract `FU4|S4` lines. E4: no (traffic). Field getters: [STATE-4 field getters](#state-4-field-getters-2026-12-08) |
| STATE-5 | `bnc3_vs`; addendum on `bnc1_tvs` 192.168.9.24:19941 | 21.1.0.1 build 0.0.26 | **Execution**. The `after` callback sees the current request marker and no cached headers. It never runs if the client closes first. | STATE-5, [§STATE-5](#state-5--timer-scope-across-request-boundaries-and-closure-slot-3), [addendum](#state-5-addendum--t4-client-closes-with-timer-pending-reps-2-and-3-slot-1). Raw: ltm extract `FU3|` and `FU1|` lines, plus the 13:07–13:09 TMM restart. E4: no (traffic) |
| STATE-6 | `HTTP_REQUEST` on `bnc4_vs` (no pool, local responses), main table and subtable `bnc4_sub` | 21.1.0.1 build 0.0.26 | **Execution**. `table lookup` refreshes the idle timer and `-notouch` does not. Lifetime is enforced anyway. Entries are visible on all 4 TMMs. | STATE-6, [§STATE-6](#state-6--table-timeout-lifetime-and-touch-slot-4). Raw: ltm extract `FU4|S6|` lines. Lab keys deleted and observed absent. E4: no (traffic). Count forms: [STATE-6 count and touch](#state-6-count-and-touch-2026-12-08) |
| STATE-7 | `RULE_INIT`: loaded unattached, then attached to `bnc2_vs`, then reloaded | 21.1.0.1 build 0.0.26 | **Load and execution**. `RULE_INIT` runs once per TMM (4×) at load. HTTP commands load with a warning and fail at run time. | STATE-7, [§STATE-7](#state-7--rule_init-execution-vs-rule-loading). Raw: ltm extract `FU2|S7|` lines. E4: no (`bnc2_s7_*` names, no trap) |
| STATE-8 | `bnc3_tvs` 192.168.9.24:19933 (`tcp` only, SNAT automap, pool dev:19973) | 21.1.0.1 build 0.0.26 | **Execution**. `TCP::collect 4` gives one `CLIENT_DATA` with `abcd`. The server connection opens after it. Release is implicit at the end of the event. | STATE-8, [§STATE-8](#state-8--tcp-collection-side-and-release-slot-3). Raw: ltm extract `FU3|S8` lines. E4: no (traffic). Teardown order: [STATE-8 attached teardown](#state-8-attached-teardown-2026-12-08) |
| GROUP-1 | `HTTP_REQUEST` on `bnc2_vs`; internal groups `bnc2_dg_a`/`bnc2_dg_b`, external `bnc2_dg_x` | 21.1.0.1 build 0.0.26 | **Execution**. `class match … starts_with` returns the longest matching record. `class search` matches the reverse direction. `class names` with `lsearch -exact` agrees with `class match … equals`. | GROUP-1, [§GROUP-1](#group-1--data-group-direction-ordering-exact-lookups). Raw: ltm extract `FU2|` lines. E4: no (traffic) |
| PERF-2 | As PERF-1; groups `bnc4_dg` (3 records) and `bnc4_dg2` (200) | 21.1.0.1 build 0.0.26 | **Execution counters**, same method and scope as PERF-1. The differences are within batch spread. | PERF-2, [§PERF-2](#perf-2--repeated-transformations-and-data-group-lookup-timing-slot-4). Raw counters in the section. E4: no (traffic) |
| SCOPE-1 | **Second build: unavailable**, because only the 21.1.0.1 image existed. LTM `DNS_REQUEST` on `bnc1_dvs` (`udp`, `dns`). GTM addendum: `gtm rule` on a wide IP, `DNS_REQUEST` and `LB_SELECTED`, GTM provisioned `nominal` | 21.1.0.1 build 0.0.26 | **Load and execution**. Every expression loads, and evaluation matches LTM. `DNS::question name` fails in `LB_SELECTED`. A `gtm rule` merged while GTM was unprovisioned was stored silently. | SCOPE-1, [§SCOPE-1](#scope-1-second-build--gtm-vocabulary), [addendum](#scope-1-addendum--gtm-vocabulary-on-a-real-gtm-listener-slot-1). Raw: gtm extract and ltm extract `FU1|` lines. Unretained `raw/SCOPE-1-GTM.txt`. E4: no (config saves, see above) |

### 2026-12-08 comparisons

All of these ran on 2026-12-08 against the same appliance and build. Objects were named `__tcl_lsp_probe_fu21_*`, and
each name was checked absent before it was created. Teardown was registered at exit, every delete was followed by an
absence proof, and the configuration was never saved. Each transcript records its initial and restored state. A
traffic row attaches rules to an isolated probe virtual so that the handler runs. It is therefore
`e4_conforming: false`, and the attachment and its reason are recorded. A `RULE_INIT` observation is taken before
anything is attached.

| ID | Context | Build | Observed fact | Provenance |
|---|---|---|---|---|
| LOAD-2 arithmetic | `RULE_INIT` (unattached, 4 TMMs) and `CLIENT_ACCEPTED` on `__tcl_lsp_probe_fu21_l2c_vs` 192.168.9.24:19951 (`tcp` only, no pool), one rule per expression | 21.1.0.1 build 0.0.26 | **Load**: all 9 rules accepted. **Execution**: catch code, result and `::errorCode` for each expression. See [LOAD-2 arithmetic completion](#load-2-arithmetic-completion-2026-12-08). | [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/LOAD-2-arith-20261208T100610Z.txt), [rules](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/LOAD-2-arith/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/expr_probe.py). E4: `RULE_INIT` rows yes (unattached); `CLIENT_ACCEPTED` rows no (attached to the probe virtual so the handler runs) |
| RE-3 equality tier | As LOAD-2 arithmetic, 54 rules | 21.1.0.1 build 0.0.26 | **Load**: all 54 accepted, with no warnings. **Execution**: results identical in `RULE_INIT` and `CLIENT_ACCEPTED`. See [RE-3 equality tier](#re-3-equality-tier-2026-12-08). | [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/RE-3-equality-20261208T100739Z.txt), [rules](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/RE-3-equality/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/expr_probe.py). E4: as LOAD-2 arithmetic |
| STATE-3 stream IDs | `HTTP_REQUEST`/`HTTP_RESPONSE` on `__tcl_lsp_probe_fu21_s3id_vs` :19953: `tcp`, client-ssl (clientside), `http`, http2 (clientside), http2 `activation-modes { always }` (serverside), `httprouter`. Client HTTP/2 over TLS (ALPN `h2`); server h2c prior knowledge | 21.1.0.1 build 0.0.26 | **Execution**. `HTTP2::stream` returns the client stream ID in `HTTP_REQUEST` and the server-side stream ID in `HTTP_RESPONSE`. See [STATE-3 stream IDs](#state-3-stream-ids-2026-12-08). | [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-3-stream-ids-20261208T101619Z.txt), [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/STATE-3-stream-ids/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/s3_streams.py). E4: no (traffic) |
| STATE-4 field getters | `HTTP_REQUEST`, `LB_SELECTED`, `LB_FAILED`, `SERVER_CONNECTED` and `HTTP_RESPONSE` on `__tcl_lsp_probe_fu21_s4f_vs` :19954 (`tcp`, `http`, SNAT automap), HTTP/1.1 both sides | 21.1.0.1 build 0.0.26 | **Execution**. `LB::server` and its `pool`/`addr`/`port` fields, read around `LB::reselect`. See [STATE-4 field getters](#state-4-field-getters-2026-12-08). | [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-4-field-getters-20261208T101755Z.txt), [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/STATE-4-field-getters/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/s4_fields.py). E4: no (traffic) |
| STATE-6 count and touch | `HTTP_REQUEST` on `__tcl_lsp_probe_fu21_s6c_vs` :19956 (`tcp`, `http`, no pool, local responses), probe-named subtables | 21.1.0.1 build 0.0.26 | **Load**: `table keys … -notouch -count` is rejected in both option orders. **Execution**: the count forms and idle refresh. See [STATE-6 count and touch](#state-6-count-and-touch-2026-12-08). | [load rejection](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-6-count-touch-20261208T102010Z.txt) with its [rule](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/STATE-6-count-touch/__tcl_lsp_probe_fu21_s6c_rule.rejected-20261208T102010Z.conf); [measured run](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-6-count-touch-20261208T102033Z.txt), [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/STATE-6-count-touch/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/s6_count.py). Lab subtables were deleted and observed empty. E4: no (traffic) |
| STATE-8 attached teardown | `CLIENT_ACCEPTED`, `SERVER_CONNECTED`, `SERVER_CLOSED` and `CLIENT_CLOSED` on `__tcl_lsp_probe_fu21_s8t_vs` :19958 (`tcp` only, SNAT automap, pool dev:19988). Control on `…_pre_vs` :19959 with `TCP::collect 4` | 21.1.0.1 build 0.0.26 | **Execution**. The order of the two close events for client-initiated and backend-initiated orderly closes. See [STATE-8 attached teardown](#state-8-attached-teardown-2026-12-08). | [transcript](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/STATE-8-attached-teardown-20261208T102220Z.txt), [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/STATE-8-attached-teardown/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/s8_teardown.py). E4: no (traffic) |
| PERF-3 | `HTTP_REQUEST` on `__tcl_lsp_probe_fu21_p3_vs` :19957 (`tcp`, `http`, no pool). Measured rule at priority 500 with **no** `timing on`; responder at priority 900. `ltm rule-profiler` filtered to that virtual, the measured rule and `HTTP_REQUEST`, with all seven occurrence types, publishing to a probe-owned high-speed-log destination on the client host | 21.1.0.1 build 0.0.26 | **Availability**: the profiler is present on this build. **Execution**: per-request record sequences for the 14 verified PERF-1/PERF-2 bodies. See [PERF-3 VM instruction profiling](#perf-3-vm-instruction-profiling-2026-12-08). | [run](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-20261208T103406Z.txt), [summary](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-20261208T103406Z.summary.md), raw records `PERF-3-vm-profile-20261208T103406Z.<variant>.<batch>.records.txt` and `.hsl.raw`; interface runs `PERF-3-vm-profile-interface-*`; [objects](../../../scripts/dev/bigip-probes/irules/bigip-21-follow-up/PERF-3-vm-profile/), [driver](../../../scripts/dev/bigip-probes/lib/fu21/perf3_profile.py), [summariser](../../../scripts/dev/bigip-probes/lib/fu21/perf3_summarise.py). E4: no (traffic) |

No consumer in the analyser reads these 2026-12-08 results yet, so no hermetic model fixture was added for them.

---

## LOAD-1 rule-source size limit and Unicode storage

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM, partition /Common. One build only. Rule name fixed: `bnc1_x` (/Common). Event `CLIENT_ACCEPTED`; no virtual attached (storage test).

Surface status: **merge file** (`tmsh load sys config merge file`) measured; **REST** (iControl REST on box, `POST /mgmt/tm/ltm/rule`, field `apiAnonymous`, via `curl -u admin: http://localhost:8100`) measured; **tmsh create** (`tmsh create ltm rule NAME <text>`) measured, with caveats; **GUI** covered separately by the coordinator (Chrome), not measured here.

Generator: <run-notes>/slot1/l1lib.py (`mk(n, ch, sub, lead, trail, crlf)`), driver l1run.py / l1b.py (copies in raw/LOAD-1-bodies/). Padded bodies saved exactly (UTF-8, no newline conversion) in <run-notes>/raw/LOAD-1-bodies/<label>.tcl.

Body template (`mk(n)`, exactly n Unicode scalars): `"\nwhen CLIENT_ACCEPTED {\n# " + "x"*k + "\n}\n"` i.e. leading newline, comment padding, trailing newline. Wrapper for merge: `ltm rule /Common/bnc1_x {` + body + `}` (wrapper adds ~32 bytes outside "body"); REST body is the identical string in `apiAnonymous`.

### Boundary result (exact)

* **Storage limit is on the rule definition string, max 65520, counted in UTF-8 BYTES** (not scalars, not UTF-16 units), after mcpd/tmsh trims leading whitespace (the leading newline). Error text (REST 400 and merge identical): `01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:N`.
* For the template body: **n=65521 accepted, n=65522 first rejected** (received:65521) on both merge and REST. The runbook's four sizes 65518-65521 are all ACCEPTED on merge and REST. (received = n minus the stripped leading newline; with 2 leading newlines, n=65522 is accepted: `lead_nl_65522` ok; trailing extra newline also does not count: `trail_nl_65522` ok.)
* Far above the limit (REST: n=66000, 70000, 131072; merge: n=66000, 70000) a different, earlier error fires: REST 500 / merge `cfg exception: (MCP call 'mcpmsg_set_string_item(msg, CID2TAG(m_cid), val.c_str())' failed with error: 16908375, 01020057:3: The string with more than 65535 characters cannot be stored in a message.)` (n=66000/70000/131072 measured on REST; 66000/70000 on merge). This is a transport/message-size rejection, separate from the 65520 storage-limit rejection (65522..~65535).
* **tmsh create** re-tokenises and re-serialises the text (comments dropped, whitespace normalised, `{x}` becomes `{ x }`), so the stored definition is **n+3** bytes for `when CLIENT_ACCEPTED { set p {xxx} }`: accepted at n=65516 and n=65517 (REST read-back 65518 and 65519 chars), first rejected n=65518 (`received:65521`). Run with padding as an inert braced `set p {xxx...}` since comments cannot survive `tmsh create`.
* Unicode (UTF-8 bytes decide): 4-byte U+1F642 (🙂, 1 scalar / 2 UTF-16 units / 4 bytes) substituted for one `x`: merge and REST accepted at n=65517 (bytes 65520) and n=65518 (bytes 65521, utf16 65519, scalars 65518); **rejected at n=65519** (bytes 65522, scalars 65519, utf16 65520, received:65521). So 65519 scalars/65520 UTF-16 units is rejected while 65518 scalars is accepted: unit is bytes.
* `é` (2 bytes), `ü`, `§`, `中` are REJECTED at load even in SHORT rules, on merge, REST (raw UTF-8 JSON) and tmsh create: error `01070151:3: Rule [/Common/bnc1_x] error: /Common/bnc1_x:1: error: [braces are required around the expression][when CLIENT_ACCEPTED {\n# aéb\n}]` (misleading syntax error; occurs for comment and for braced-value placement). So the é-substitution cannot test the storage limit below the size error: `e_acute_65520` fails with that parse error (size ok), `e_acute_65521`/`65522` fail with `Max string size exceeded ... received:65521`/`65522` (size check fires first; bytes counted: 65522-1=65521). 🙂 works in comment and braced value on merge and tmsh create and on REST when the JSON body is raw UTF-8.
* REST transport caveat: `json.dumps` default `\ud83d\ude42` surrogate-pair JSON escapes are mangled by the box's REST parser (stored `a\x0e\t\n\nb` for `a🙂b`, no error) and `é` via `\u00e9` truncated the body (`can't parse TCL script beginning with ... # a`). Raw UTF-8 JSON (`ensure_ascii=False`, `charset=utf-8`) is faithful. Use raw UTF-8.

### Read-back behaviour (all accepted rows)

* REST GET `apiAnonymous` strips ALL leading and trailing whitespace (body returns starting `when` and ending `}`) - e.g. n=65521 submitted 65521 chars, read back 65519.
* `tmsh list ltm rule` prints `ltm rule NAME {\n` + definition (leading ws stripped; ONE trailing newline kept) + `}\n`; its body equals the REST body modulo the trailing newline (`tmsh_list_rb_stripped_equals_rest` true on all LF rows).
* CRLF: merge file with CRLF: REST read-back has NO `\r` (converted/normalised to LF, 65515/65516 chars); REST POST with CRLF keeps `\r\n` in REST read-back (has_cr true) but `tmsh list` shows no `\r` (65516/65517 chars; `tmsh list` vs REST differ). CRLF n=65521 and n=65522 both ACCEPTED on merge and REST, although LF-only n=65522 is rejected; observed only: leading `\r\n` counted as 2 stripped chars in the read-back comparison, and the merge path drops the `\r`s. Exact received counts for CRLF were not captured (accepted rows give no `received`).
* Leading/trailing blank-line rows (one factor changed): `lead_nl_65521/65522` and `trail_nl_65521/65522` ACCEPTED on both surfaces, whereas plain ASCII 65522 is rejected: a second leading newline reduces `received` by 1 (stripped); the extra trailing newline also did not count.

### Rows (merge file / REST; all exact; sizes of SUBMITTED body)

| label | surface | submitted bytes / scalars / UTF-16 | result | error | read-back (REST) bytes/scalars/utf16 | exact read-back differs from submitted by |
|---|---|---|---|---|---|---|
| ascii_65518 | rest | 65518 / 65518 / 65518 | accepted |  | 65516 / 65516 / 65516 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65518 | merge | 65518 / 65518 / 65518 | accepted |  | 65516 / 65516 / 65516 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65519 | rest | 65519 / 65519 / 65519 | accepted |  | 65517 / 65517 / 65517 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65519 | merge | 65519 / 65519 / 65519 | accepted |  | 65517 / 65517 / 65517 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65520 | rest | 65520 / 65520 / 65520 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65520 | merge | 65520 / 65520 / 65520 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65521 | rest | 65521 / 65521 / 65521 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65521 | merge | 65521 / 65521 / 65521 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 1, trail ws stripped 1, CR present False |
| ascii_65522 | rest | 65522 / 65522 / 65522 | REJECTED | {"code":400,"message":"01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65521","errorStack":[],"apiError":3} |  |  |
| ascii_65522 | merge | 65522 / 65522 / 65522 | REJECTED | Loading configuration... /   /var/tmp/bnc_058f0ac4.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65521 / Unexpected Error: Loading configuration process failed. |  |  |
| e_acute_65520 | rest | 65521 / 65520 / 65520 | REJECTED | {"code":400,"message":"can't parse TCL script beginning with\nwhen CLIENT_ACCEPTED {\n# xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n","errorStack":[],"apiError":26214401} |  |  |
| e_acute_65520 | merge | 65521 / 65520 / 65520 | REJECTED | Loading configuration... /   /var/tmp/bnc_a9a647ba.conf / 01070151:3: Rule [/Common/bnc1_x] error: /Common/bnc1_x:1: error: [braces are required around the expression][when CLIENT_ACCEPTED { / # xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx |  |  |
| emoji_65520 | rest | 65523 / 65520 / 65521 | REJECTED | {"code":400,"message":"01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65522","errorStack":[],"apiError":3} |  |  |
| emoji_65520 | merge | 65523 / 65520 / 65521 | REJECTED | Loading configuration... /   /var/tmp/bnc_57d60d83.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65522 / Unexpected Error: Loading configuration process failed. |  |  |
| e_acute_65521 | rest | 65522 / 65521 / 65521 | REJECTED | {"code":400,"message":"can't parse TCL script beginning with\nwhen CLIENT_ACCEPTED {\n# xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n","errorStack":[],"apiError":26214401} |  |  |
| e_acute_65521 | merge | 65522 / 65521 / 65521 | REJECTED | Loading configuration... /   /var/tmp/bnc_207953ca.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65521 / Unexpected Error: Loading configuration process failed. |  |  |
| emoji_65521 | rest | 65524 / 65521 / 65522 | REJECTED | {"code":400,"message":"01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65523","errorStack":[],"apiError":3} |  |  |
| emoji_65521 | merge | 65524 / 65521 / 65522 | REJECTED | Loading configuration... /   /var/tmp/bnc_5d07adca.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65523 / Unexpected Error: Loading configuration process failed. |  |  |
| e_acute_65522 | rest | 65523 / 65522 / 65522 | REJECTED | {"code":400,"message":"can't parse TCL script beginning with\nwhen CLIENT_ACCEPTED {\n# xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n","errorStack":[],"apiError":26214401} |  |  |
| e_acute_65522 | merge | 65523 / 65522 / 65522 | REJECTED | Loading configuration... /   /var/tmp/bnc_dd10850c.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65522 / Unexpected Error: Loading configuration process failed. |  |  |
| emoji_65522 | rest | 65525 / 65522 / 65523 | REJECTED | {"code":400,"message":"01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65524","errorStack":[],"apiError":3} |  |  |
| emoji_65522 | merge | 65525 / 65522 / 65523 | REJECTED | Loading configuration... /   /var/tmp/bnc_cbb53023.conf / 01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65524 / Unexpected Error: Loading configuration process failed. |  |  |
| lead_nl_65521 | rest | 65521 / 65521 / 65521 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 2, trail ws stripped 1, CR present False |
| lead_nl_65521 | merge | 65521 / 65521 / 65521 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 2, trail ws stripped 1, CR present False |
| trail_nl_65521 | rest | 65521 / 65521 / 65521 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 1, trail ws stripped 2, CR present False |
| trail_nl_65521 | merge | 65521 / 65521 / 65521 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 1, trail ws stripped 2, CR present False |
| crlf_65521 | rest | 65521 / 65521 / 65521 | accepted |  | 65518 / 65518 / 65518 | lead ws stripped 2, trail ws stripped 1, CR present True |
| crlf_65521 | merge | 65521 / 65521 / 65521 | accepted |  | 65515 / 65515 / 65515 | lead ws stripped 2, trail ws stripped 2, CR present False |
| lead_nl_65522 | rest | 65522 / 65522 / 65522 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 2, trail ws stripped 1, CR present False |
| lead_nl_65522 | merge | 65522 / 65522 / 65522 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 2, trail ws stripped 1, CR present False |
| trail_nl_65522 | rest | 65522 / 65522 / 65522 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 1, trail ws stripped 2, CR present False |
| trail_nl_65522 | merge | 65522 / 65522 / 65522 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 1, trail ws stripped 2, CR present False |
| crlf_65522 | rest | 65522 / 65522 / 65522 | accepted |  | 65519 / 65519 / 65519 | lead ws stripped 2, trail ws stripped 1, CR present True |
| crlf_65522 | merge | 65522 / 65522 / 65522 | accepted |  | 65516 / 65516 / 65516 | lead ws stripped 2, trail ws stripped 2, CR present False |

Separate bisection (REST, template body): 65521 ok, 65522 first rejected (binary search 65521..66000); merge: 65522 rejected, 65521 accepted (65522, 65523 give `received:65521` / `65522`; 66000 and 70000 give the 65535 message-size error). tmsh create: 65516, 65517 ok; 65518..65522 rejected (`received:` n+3).

Short ASCII control on each surface: `\nwhen CLIENT_ACCEPTED {\n# aab\n}\n` accepted, REST read-back `when CLIENT_ACCEPTED {\n# aab\n}`; `tmsh list` `ltm rule bnc1_u {\nwhen CLIENT_ACCEPTED {\n# aab\n}\n}\n`.

tmsh create syntax note: `tmsh create ltm rule NAME { when ... }` (brace-wrapped) fails with `Syntax Error: incomplete command` from `tmsh -c`; `tmsh create ltm rule NAME when CLIENT_ACCEPTED { ... }` (text passed as the remaining words, no outer braces) works. `api-anonymous` is not a property keyword (the next word is parsed as another name: `01070088:3: The requested object name (...) is invalid`). Comments are lost (`# xxx` line vanishes -> `can't parse TCL script beginning with` error when the comment swallowed the closing brace) because tmsh re-tokenises.

Interpretation: threshold for IRULE2201 on these surfaces: definition > 65520 UTF-8 bytes (leading whitespace not counted) is rejected; use bytes not characters. Non-ASCII BMP characters (é etc.) are a syntax rejection independent of size.

#### LOAD-1 · GUI surface (Configuration utility, Local Traffic › iRules › Create)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Surface: the TMUI create form (`/tmui/Control/jspmap/tmui/locallb/rule/create.jsp`) driven in Chrome. The body was placed in the form's ACE editor and submitted with **Finished**. It was read back from the rule's properties page editor and, where noted, through tmsh `list ltm rule … | od -c` and REST `apiAnonymous`. Rule `bnc0_gui_<case>`, partition `/Common`. Body = `when HTTP_REQUEST {\n  set x 1\n}\n# ` + `a` padding (+ the substituted character as the last padding character).

| Variant | Code points | UTF-16 units | UTF-8 bytes | Result | Read-back |
|---|---|---|---|---|---|
| small ASCII (no trailing newline) | 33 | 33 | 33 | accepted | equal |
| small ASCII + trailing `\n` | 34 | 34 | 34 | accepted | trailing newline removed |
| ASCII 65,518 / 65,519 / 65,520 | n | n | n | accepted | byte-for-byte equal |
| ASCII 65,521 | 65,521 | 65,521 | 65,521 | **rejected** `01070712:3: Max string size exceeded during update of attribute:definition type:rule max:65520 received:65521` | — |
| short `é` | 40 | 40 | 41 | accepted | GUI shows `é`. **Stored as the literal entity `&#233;`** (tmsh `od -c`: `& # 2 3 3 ;`) |
| short `🙂` | 40 | 41 | 43 | accepted | **stored as `&#128578;&#56898;`** (REST `apiAnonymous` ends `aaa&#128578;&#56898;`). The GUI reads it back as U+F642 + `?`, which is corrupted |
| `é` at 65,519 code points | 65,519 | 65,519 | 65,520 | rejected `… max:65520 received:65524` | — |
| `é` at 65,520 | 65,520 | 65,520 | 65,521 | rejected `… received:65525` | — |
| `🙂` at 65,516 | 65,516 | 65,517 | 65,519 | rejected `… received:65532` | — |
| `🙂` at 65,517 | 65,517 | 65,518 | 65,520 | rejected `… received:65533` | — |
| `🙂` at 65,520 | 65,520 | 65,521 | 65,523 | rejected `01070712:3: MCP call 'mcpmsg_set_string_item(m_msg, CID2TAG(cid), val.c_str())' failed with error: 16908375, 01020057:3: The string with more than 65535 characters cannot be stored in a message.` | — |
| leading `\n` + ASCII, 65,520 / 65,521 total | n | n | n | **both accepted** | leading newline removed (65,519 / 65,520) |
| ASCII + trailing `\n`, 65,520 / 65,521 total | n | n | n | **both accepted** | trailing newline removed |
| CRLF small (3 CRs) | 40 | 40 | 40 | accepted | CRs removed (37) |
| CRLF 65,520 / 65,521 (3 CRs) | n | n | n | **both accepted** | CRs removed (65,517 / 65,518) |

Interpretation:
- The GUI limit is the same mcpd limit, `max:65520`, counted on the string mcpd receives.
- On this surface, non-ASCII characters reach mcpd as HTML numeric character references: `é` becomes 6 characters and `🙂` becomes 17 (the code point entity plus a stray low-surrogate entity). The GUI threshold for non-ASCII therefore falls well below 65,520 code points. `received` is exactly (body length − 1 + entity length).
- The GUI's ACE editor (newline mode `unix`) converts CRLF to LF in the browser before submission.
- A leading or trailing blank line is stripped server-side before the size check, so 65,521 characters with one blank line is accepted.

Status: measured (GUI surface). Objects removed.

## LOAD-2 math-function lookup vs evaluation

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Virtual bnc1_vs 192.168.9.24:19921 tcp+http, no pool; rules loaded one per file via `tmsh load sys config merge file`; event CLIENT_ACCEPTED; one TCP connect from dev; log tag FU1|.

Rule A (group 1+2): `set c [catch {set result [expr {EXPR}]} r]` then log code, [string length $r], value, type (`string is integer/double`). Rule B (if-group): `catch {if {EXPR CMP} {set r yes} else {set r no}} r`. Every rule (A and B, all 17+12) LOADED with rc=0, including the unknown-function/arity/`set(1)` controls: lookup errors are runtime only (caught code 1), never load errors. Tcl comparison: /usr/local/bin/tclsh8.4 (Tcl 8.4.20 on macOS) running `catch {set result [expr $e]}`; raw in raw/LOAD-2-tclsh84.txt. GUI/other surfaces: n/a.


### Group A: `set result [expr {EXPR}]`

| expr | BIG-IP load | BIG-IP code | BIG-IP value (len, type) | tclsh8.4 code/value |
|---|---|---|---|---|
| `abs(-2)` | ok (rc 0) | 0 | `2` (len 1, int) | code=0 len=1 val=<2> |
| `double(2)` | ok (rc 0) | 0 | `2.0` (len 3, double) | code=0 len=3 val=<2.0> |
| `int(2.75)` | ok (rc 0) | 0 | `2` (len 1, int) | code=0 len=1 val=<2> |
| `rand()` | ok (rc 0) | 0 | `0.00422575511235` (len 16, double) | code=0 len=13 val=<0.65782331054> |
| `round(2.75)` | ok (rc 0) | 0 | `3` (len 1, int) | code=0 len=1 val=<3> |
| `srand(1)` | ok (rc 0) | 0 | `7.82636925943e-06` (len 17, double) | code=0 len=17 val=<7.82636925943e-06> |
| `wide(2)` | ok (rc 0) | 0 | `2` (len 1, int) | code=0 len=1 val=<2> |
| `sin(0.0)` | ok (rc 0) | 1 | `unknown math function "sin"` (len 27, -) | code=0 len=3 val=<0.0> |
| `2 + 3` | ok (rc 0) | 0 | `5` (len 1, int) | code=0 len=1 val=<5> |
| `abs()` | ok (rc 0) | 1 | `too few arguments for math function` (len 35, -) | code=1 len=35 val=<too few arguments for math function> |
| `tcl_lsp_probe_missing(1)` | ok (rc 0) | 1 | `unknown math function "tcl_lsp_probe_missing"` (len 45, -) | code=1 len=45 val=<unknown math function "tcl_lsp_probe_missing"> |
| `set(1)` | ok (rc 0) | 1 | `unknown math function "set"` (len 27, -) | code=1 len=27 val=<unknown math function "set"> |
| `ceil(2.25)` | ok (rc 0) | 1 | `unknown math function "ceil"` (len 28, -) | code=0 len=3 val=<3.0> |
| `floor(2.75)` | ok (rc 0) | 1 | `unknown math function "floor"` (len 29, -) | code=0 len=3 val=<2.0> |
| `sqrt(4)` | ok (rc 0) | 1 | `unknown math function "sqrt"` (len 28, -) | code=0 len=3 val=<2.0> |
| `min(1, 2)` | ok (rc 0) | 1 | `unknown math function "min"` (len 27, -) | code=1 len=27 val=<unknown math function "min"> |
| `max(1, 2)` | ok (rc 0) | 1 | `unknown math function "max"` (len 27, -) | code=1 len=27 val=<unknown math function "max"> |

Group 2 caution: BIG-IP has NO `ceil`, `floor`, `sqrt`, `min`, `max`, `sin` (error text `unknown math function "NAME"`); stock 8.4 has ceil/floor/sqrt/sin but not min/max. Present on BIG-IP in this measurement: abs, double, int, rand, round, srand, wide.


Exact runtime error texts (code 1): arity `too few arguments for math function` (len 35); unknown `unknown math function "tcl_lsp_probe_missing"` (len 45); `unknown math function "set"` (len 27); `unknown math function "sin"` (len 27). Identical arity/unknown texts to stock 8.4.


### Group B: `if {EXPR CMP}` (separate rules)

| condition | BIG-IP load | code | result | tclsh8.4 |
|---|---|---|---|---|
| `abs(-2) == 2` | ok | 0 | yes | code=0 val=<yes> |
| `double(2) == 2.0` | ok | 0 | yes | code=0 val=<yes> |
| `int(2.75) == 2` | ok | 0 | yes | code=0 val=<yes> |
| `rand() >= 0` | ok | 0 | yes | code=0 val=<yes> |
| `round(2.75) == 3` | ok | 0 | yes | code=0 val=<yes> |
| `srand(1) >= 0` | ok | 0 | yes | code=0 val=<yes> |
| `wide(2) == 2` | ok | 0 | yes | code=0 val=<yes> |
| `sin(0.0) == 0.0` | ok | 1 | unknown math function "sin" | code=0 val=<yes> |
| `2 + 3 == 5` | ok | 0 | yes | code=0 val=<yes> |
| `abs() == 0` | ok | 1 | too few arguments for math function | n/a |
| `tcl_lsp_probe_missing(1) == 0` | ok | 1 | unknown math function "tcl_lsp_probe_missing" | n/a |
| `set(1) == 0` | ok | 1 | unknown math function "set" | n/a |

### rand()/srand(1) types and repeat

rand(): double (`0.00422575511235` batch 1; `0.131537788143` in batches 2 and 3, each batch reloads the rules) - success, type double. srand(1): returns double `7.82636925943e-06` in all 3 batches, identical to stock tclsh8.4 `srand(1)` (`7.82636925943e-06`). Repeat count 3 for abs/rand/srand, 1 for the rest. Raw: raw/l2a_raw.json, raw/l2b_raw.json, raw/LOAD-2-repeat{2,3}.txt.

## RE-1 regex vs string-operator equivalence

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (ltm/apm/asm provisioned; gtm not provisioned). Virtual bnc1_vs 192.168.9.24:19921, profiles tcp+http, no pool, snat automap; one rule attached per expression, rules loaded one at a time with `tmsh load sys config merge file`, event CLIENT_ACCEPTED, triggered by one bare TCP connect from dev (192.168.9.80). Log tag FU1|. Rule template: `set c [catch {EXPR} r]; log local0. "FU1|ID|...code=$c|val=<$r>"`.

Status: measured (all 11 rows + extra (?n) negatives); every rule loaded (rc=0); every expression completed code=0. Repeat count 1 (RE-3 reruns showed the engine deterministic). Subjects were built inside Tcl with double-quoted escapes (`"\nabc"`); `\n` below = newline char; `slen` = [string length]. Pattern is a braced constant in `expr {$s matches_regex {PAT}}`; plain form is `expr {$s OP {LIT}}`. Note: the runbook table's `^/api/health$\|^/api/` is Markdown escaping; the tested pattern is `^/api/health$|^/api/`.

Columns: regex result / plain-operator result; `DIFF` marks disagreement.


### RE1a  matches_regex `abc`  vs  `$s contains {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xabc` | 4 | 1 (code 0) | 1 (code 0) |  |
| `abcx` | 4 | 1 (code 0) | 1 (code 0) |  |
| `ABC` | 3 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `\nabc` | 4 | 1 (code 0) | 1 (code 0) |  |
| `abc\n` | 4 | 1 (code 0) | 1 (code 0) |  |

### RE1b  matches_regex `^abc`  vs  `$s starts_with {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abcx` | 4 | 1 (code 0) | 1 (code 0) |  |
| `ABC` | 3 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `\nabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abc\n` | 4 | 1 (code 0) | 1 (code 0) |  |

### RE1c  matches_regex `abc$`  vs  `$s ends_with {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xabc` | 4 | 1 (code 0) | 1 (code 0) |  |
| `abcx` | 4 | 0 (code 0) | 0 (code 0) |  |
| `ABC` | 3 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `\nabc` | 4 | 1 (code 0) | 1 (code 0) |  |
| `abc\n` | 4 | 0 (code 0) | 0 (code 0) |  |

### RE1d  matches_regex `^abc$`  vs  `$s equals {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abcx` | 4 | 0 (code 0) | 0 (code 0) |  |
| `ABC` | 3 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `\nabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abc\n` | 4 | 0 (code 0) | 0 (code 0) |  |

### RE1e  matches_regex `^a\.b$`  vs  `$s equals {a.b}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `a.b` | 3 | 1 (code 0) | 1 (code 0) |  |
| `axb` | 3 | 0 (code 0) | 0 (code 0) |  |
| `A.B` | 3 | 0 (code 0) | 0 (code 0) |  |
| `a.b\n` | 4 | 0 (code 0) | 0 (code 0) |  |

### RE1f  matches_regex `^/api/health$|^/api/`  vs  `$s starts_with {/api/}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `/api/health` | 11 | 1 (code 0) | 1 (code 0) |  |
| `/api/v2` | 7 | 1 (code 0) | 1 (code 0) |  |
| `/api` | 4 | 0 (code 0) | 0 (code 0) |  |
| `/other` | 6 | 0 (code 0) | 0 (code 0) |  |

### RE1g  matches_regex `^(?:ab){2}c$`  vs  `$s equals {ababc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `ababc` | 5 | 1 (code 0) | 1 (code 0) |  |
| `abc` | 3 | 0 (code 0) | 0 (code 0) |  |
| `abababc` | 7 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `ababc\n` | 6 | 0 (code 0) | 0 (code 0) |  |

### RE1h  matches_regex `\Aabc\Z`  vs  `$s equals {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abcx` | 4 | 0 (code 0) | 0 (code 0) |  |
| `ABC` | 3 | 0 (code 0) | 0 (code 0) |  |
| `` | 0 | 0 (code 0) | 0 (code 0) |  |
| `\nabc` | 4 | 0 (code 0) | 0 (code 0) |  |
| `abc\n` | 4 | 0 (code 0) | 0 (code 0) |  |

### RE1i  matches_regex `(?i)abc`  vs  `$s contains {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `ABC` | 3 | 1 (code 0) | 0 (code 0) | DIFF |
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `xABCx` | 5 | 1 (code 0) | 0 (code 0) | DIFF |

### RE1j  matches_regex `(?n)^abc$`  vs  `$s contains {abc}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `x\nabc\ny` | 7 | 1 (code 0) | 1 (code 0) |  |
| `abc` | 3 | 1 (code 0) | 1 (code 0) |  |
| `abc\n` | 4 | 1 (code 0) | 1 (code 0) |  |
| `\nabc` | 4 | 1 (code 0) | 1 (code 0) |  |

### RE1k  matches_regex `abc|def`  vs  `$s contains {def}`

| subject | slen | matches_regex | plain | |
|---|---|---|---|---|
| `def` | 3 | 1 (code 0) | 1 (code 0) |  |
| `abc` | 3 | 1 (code 0) | 0 (code 0) | DIFF |
| `xdefx` | 5 | 1 (code 0) | 1 (code 0) |  |

### RE1j2 extra: `(?n)^abc$` negative controls (matches_regex only)

| subject | result |
|---|---|
| `xabc` | 0 (code 0) |
| `abcx` | 0 (code 0) |
| `x\nabcx` | 0 (code 0) |
| `a\nabc\nb` | 1 (code 0) |

Interpretation (observed): `$` matches only at true end of string (not before a trailing newline); `^` only at true start; `\A`/`\Z` behave as `^`/`$`; `(?n)` makes ^/$ match at line boundaries; `(?i)` has no plain-operator equivalent (DIFF rows RE1i); alternation `abc|def` is not equal to `contains {def}` (DIFF on `abc`). In all plain-vs-regex pairs for RE1a-RE1h, results were identical on every subject including the newline subjects.

## RE-2 regex address / hostname controls

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (ltm/apm/asm provisioned; gtm not provisioned). Virtual bnc1_vs 192.168.9.24:19921, profiles tcp+http, no pool, snat automap; one rule attached per expression, rules loaded one at a time with `tmsh load sys config merge file`, event CLIENT_ACCEPTED, triggered by one bare TCP connect from dev (192.168.9.80). Log tag FU1|. Rule template: `set c [catch {EXPR} r]; log local0. "FU1|ID|...code=$c|val=<$r>"`.

Status: measured for IPv4, IPv6 (braced and two double-quoted forms), FQDN (matches_regex and regexp both, per row). Getter-based (HTTP::host) variant: not run here; another slot measures HTTP-3; the literal strings from the runbook were used as subjects (incl. `api.example.test:8080`, trailing-dot, uppercase). Every rule loaded (rc=0); all completion codes 0. Rerun: RE2c first load was rejected because MY log line contained the literal `[2001:db8::1]` inside a double-quoted string (`undefined procedure: 2001:db8::1` at load: command substitution in the string); fixed by logging the pattern through a braced variable and re-measured (the rejected variant is a load-time command-substitution check, not a regex result). Pattern shown is the effective string the engine received: braced words keep backslashes verbatim.

mr = `expr {$s matches_regex {PAT}}`; regexp = `regexp {PAT} $s` (braced constant); for RE2e/RE2f the pattern is a variable set from a double-quoted word.


### RE2a  IPv4 unescaped

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^192.0.2.42$` | `192.0.2.42` | 10 | 1 (code 0) | 1 (code 0) |
| `^192.0.2.42$` | `192.0.2.43` | 10 | 0 (code 0) | 0 (code 0) |
| `^192.0.2.42$` | `192x0x2x42` | 10 | 1 (code 0) | 1 (code 0) |

### RE2b  IPv4 escaped

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^192\.0\.2\.42$` | `192.0.2.42` | 10 | 1 (code 0) | 1 (code 0) |
| `^192\.0\.2\.42$` | `192.0.2.43` | 10 | 0 (code 0) | 0 (code 0) |
| `^192\.0\.2\.42$` | `192x0x2x42` | 10 | 0 (code 0) | 0 (code 0) |

### RE2c  IPv6 brackets unescaped (braced) = bracket expression

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^[2001:db8::1]$` | `2001:db8::1` | 11 | 0 (code 0) | 0 (code 0) |
| `^[2001:db8::1]$` | `2` | 1 | 1 (code 0) | 1 (code 0) |
| `^[2001:db8::1]$` | `` | 0 | 0 (code 0) | 0 (code 0) |
| `^[2001:db8::1]$` | `[2001:db8::1]` | 13 | 0 (code 0) | 0 (code 0) |

### RE2d  IPv6 brackets escaped (braced)

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^\[2001:db8::1\]$` | `2001:db8::1` | 11 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `2` | 1 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `` | 0 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `[2001:db8::1]` | 13 | 1 (code 0) | 1 (code 0) |

### RE2e  IPv6 double-quoted source `"^\\\[2001:db8::1\\\]\$"` (effective `^\[2001:db8::1\]$`)

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^\[2001:db8::1\]$` | `2001:db8::1` | 11 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `2` | 1 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `` | 0 | 0 (code 0) | 0 (code 0) |
| `^\[2001:db8::1\]$` | `[2001:db8::1]` | 13 | 1 (code 0) | 1 (code 0) |

### RE2f  IPv6 double-quoted source `"^\[2001:db8::1\]\$"` (effective `^[2001:db8::1]$`, a char class)

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^[2001:db8::1]$` | `2001:db8::1` | 11 | 0 (code 0) | 0 (code 0) |
| `^[2001:db8::1]$` | `2` | 1 | 1 (code 0) | 1 (code 0) |
| `^[2001:db8::1]$` | `` | 0 | 0 (code 0) | 0 (code 0) |
| `^[2001:db8::1]$` | `[2001:db8::1]` | 13 | 0 (code 0) | 0 (code 0) |

### RE2g  FQDN unescaped

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^api.example.test$` | `API.example.test` | 16 | 0 (code 0) | 0 (code 0) |
| `^api.example.test$` | `api.example.test.` | 17 | 0 (code 0) | 0 (code 0) |
| `^api.example.test$` | `api.example.test:8080` | 21 | 0 (code 0) | 0 (code 0) |
| `^api.example.test$` | `api.example.test` | 16 | 1 (code 0) | 1 (code 0) |
| `^api.example.test$` | `apixexamplextest` | 16 | 1 (code 0) | 1 (code 0) |

### RE2h  FQDN escaped

| effective pattern | subject | slen | mr | regexp |
|---|---|---|---|---|
| `^api\.example\.test$` | `API.example.test` | 16 | 0 (code 0) | 0 (code 0) |
| `^api\.example\.test$` | `api.example.test.` | 17 | 0 (code 0) | 0 (code 0) |
| `^api\.example\.test$` | `api.example.test:8080` | 21 | 0 (code 0) | 0 (code 0) |
| `^api\.example\.test$` | `api.example.test` | 16 | 1 (code 0) | 1 (code 0) |
| `^api\.example\.test$` | `apixexamplextest` | 16 | 0 (code 0) | 0 (code 0) |

Interpretation: unescaped `.` matches any char (`192x0x2x42` and `apixexamplextest` match); unescaped `[2001:db8::1]` is a character class (matches single `2`, not the bracketed address); escaped form matches only the literal bracketed text, not bare `2001:db8::1` (IPv6 without brackets does not match either form). Case-sensitive (API.example.test no match); trailing dot and `:8080` suffix do not match the anchored pattern. matches_regex and regexp agreed on every row.

## RE-2 addendum — getter-based rows on live `[HTTP::host]` (slot 1)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (+GTM provisioned; not involved). Same runs, virtuals and rules as HTTP-3-H2.md (HTTP/1.1: `bnc1_vs1` :19931 tcp+http, rule `bnc1_h1`; HTTP/2: `bnc1_vs` :19921 tcp+clientssl+http+http2, rule `bnc1_h`), event HTTP_REQUEST, 2 reps each. Log tag `FU1|R|`.

| Variant | Status |
| --- | --- |
| HTTP/1.1, the 5 HTTP-3 Host inputs + 9 RE-2 literal subjects sent as Host | measured (2 reps) |
| HTTP/2, the 5 `:authority` inputs + conflict row (`host: other.example.test`) | measured (2 reps) |

Rule fragment (both rules; patterns in a braced list, so the engine receives them verbatim — same effective patterns as RE-2):
```tcl
set h [HTTP::host]
set pats {v4u {^192.0.2.42$} v4e {^192\.0\.2\.42$} v6u {^[2001:db8::1]$} v6e {^\[2001:db8::1\]$} fqu {^api.example.test$} fqe {^api\.example\.test$}}
foreach {pid pat} $pats {
    set c1 [catch {expr {$h matches_regex $pat}} r1]
    set c2 [catch {regexp $pat $h} r2]
    log local0. "FU1|R|$mk|$pid|pat=<$pat>|subj=<$h>([string length $h])|mr=$c1/$r1|regexp=$c2/$r2"
}
```
Both rules loaded rc=0 (no warning). All 252 evaluations returned code 0; `matches_regex` and `regexp` agreed on every row; H1 and H2 agreed on every shared subject; rep 1 = rep 2.

### Results (`1` = match; every cell is code 0 for both `matches_regex` and `regexp`)

Live `[HTTP::host]` (char length) — equals the sent Host / `:authority` byte-for-byte in every row (see HTTP-3-H2.md).

| `[HTTP::host]` | len | source | `^192.0.2.42$` | `^192\.0\.2\.42$` | `^[2001:db8::1]$` | `^\[2001:db8::1\]$` | `^api.example.test$` | `^api\.example\.test$` |
|---|---|---|---|---|---|---|---|---|
| `api.example.test` | 16 | HTTP-3 (H1, H2) | 0 | 0 | 0 | 0 | **1** | **1** |
| `API.example.test:8080` | 21 | HTTP-3 (H1, H2) | 0 | 0 | 0 | 0 | 0 | 0 |
| `api.example.test.` | 17 | HTTP-3 (H1, H2) | 0 | 0 | 0 | 0 | 0 | 0 |
| `192.0.2.42:8080` | 15 | HTTP-3 (H1, H2) | 0 | 0 | 0 | 0 | 0 | 0 |
| `[2001:db8::1]:8080` | 18 | HTTP-3 (H1, H2) | 0 | 0 | 0 | 0 | 0 | 0 |
| `other.example.test` | 18 | H2 conflict (`host` field) | 0 | 0 | 0 | 0 | 0 | 0 |
| `192.0.2.42` | 10 | RE-2 subject (H1) | **1** | **1** | 0 | 0 | 0 | 0 |
| `192x0x2x42` | 10 | RE-2 subject (H1) | **1** | 0 | 0 | 0 | 0 | 0 |
| `192.0.2.43` | 10 | RE-2 subject (H1) | 0 | 0 | 0 | 0 | 0 | 0 |
| `[2001:db8::1]` | 13 | RE-2 subject (H1) | 0 | 0 | 0 | **1** | 0 | 0 |
| `2001:db8::1` | 11 | RE-2 subject (H1) | 0 | 0 | 0 | 0 | 0 | 0 |
| `2` | 1 | RE-2 subject (H1) | 0 | 0 | **1** | 0 | 0 | 0 |
| `apixexamplextest` | 16 | RE-2 subject (H1) | 0 | 0 | 0 | 0 | **1** | 0 |
| `API.example.test` | 16 | RE-2 subject (H1) | 0 | 0 | 0 | 0 | 0 | 0 |
| `api.example.test:8080` | 21 | RE-2 subject (H1) | 0 | 0 | 0 | 0 | 0 | 0 |

The empty-string RE-2 subject was not sent (an empty Host is not a host input). Every RE-2-subject row reproduces RE-2's literal-string result exactly (BIG-IP passed the Host through unchanged, so getter and literal results are identical).

Interpretation: with real getter values, every HTTP-3 input carrying a port, an upper-case label or a trailing dot fails all six anchored patterns; only bare `api.example.test` matches the FQDN pair, and the unescaped forms keep their RE-2 false positives (`192x0x2x42`, `apixexamplextest`, `2` for the bracket class).

Raw: raw/HTTP-3-H2.txt (`FU1|R|` lines). Script: slot1/h.py.

## RE-3 bare `matches` semantics and precedence

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (ltm/apm/asm provisioned; gtm not provisioned). Virtual bnc1_vs 192.168.9.24:19921, profiles tcp+http, no pool, snat automap; one rule attached per expression, rules loaded one at a time with `tmsh load sys config merge file`, event CLIENT_ACCEPTED, triggered by one bare TCP connect from dev (192.168.9.80). Log tag FU1|. Rule template: `set c [catch {EXPR} r]; log local0. "FU1|ID|...code=$c|val=<$r>"`.

Status: measured, all rows loaded (rc=0) and completed code=0. Repeat 2 (RE3 rows run in two batches with identical values). Each row is a separate rule: `set c [catch {expr {EXPR}} r]`.


| # | expression | load | code | value |
|---|---|---|---|---|
| 0 | `"abcd" matches "bc"` | ok | 0 | 0 |
| 1 | `"abcd" matches "ab*"` | ok | 0 | 1 |
| 2 | `"abcd" matches "abcd"` | ok | 0 | 1 |
| 3 | `"abcd" equals "bc"` | ok | 0 | 0 |
| 4 | `"abcd" equals "abcd"` | ok | 0 | 1 |
| 5 | `"abcd" contains "bc"` | ok | 0 | 1 |
| 6 | `"abcd" matches_glob "bc"` | ok | 0 | 0 |
| 7 | `"abcd" matches_glob "ab*"` | ok | 0 | 1 |
| 8 | `"abcd" matches_regex "bc"` | ok | 0 | 1 |
| 9 | `"abcd" matches_regex "ab*"` | ok | 0 | 1 |
| 10 | `"abcd" matches_regex "^abcd$"` | ok | 0 | 1 |
| 11 | `"abcd" matches_glob "abcd"` | ok | 0 | 1 |
| 12 | `"abcd" contains "ab*"` | ok | 0 | 0 |
| 13 | `"abcd" equals "ab*"` | ok | 0 | 0 |
| 14 | `1 or 0 matches 0` | ok | 0 | 1 |
| 15 | `(1 or 0) matches 0` | ok | 0 | 0 |
| 16 | `1 or (0 matches 0)` | ok | 0 | 1 |
| 17 | `1 or 0 matches_glob 0` | ok | 0 | 1 |
| 18 | `(1 or 0) equals 0` | ok | 0 | 0 |
| 19 | `1 or (0 equals 0)` | ok | 0 | 1 |
| 20 | `0 or 0 matches 0` | ok | 0 | 1 |
| 21 | `1 and 0 matches 0` | ok | 0 | 1 |

#### Precedence disambiguation rows (RE3x, added because `1 and 0 matches 0` and `0 or 0 matches 0` are ambiguous)

| expression | load | code | value |
|---|---|---|---|
| `0 and 0 matches 0` | ok | 0 | 0 |
| `0 and 0 matches_glob 0` | ok | 0 | 0 |
| `0 and 0 equals 0` | ok | 0 | 0 |
| `0 and 0 contains 0` | ok | 0 | 0 |
| `1 or 1 matches 0` | ok | 0 | 1 |
| `(0 and 0) matches 0` | ok | 0 | 1 |
| `0 and (0 matches 0)` | ok | 0 | 0 |
| `0 or 0 equals 0` | ok | 0 | 1 |

Interpretation (observed values only): bare `matches` on `"abcd"` returns 0 for `bc`, 1 for `ab*`, 1 for `abcd` - same as matches_glob on all three and different from matches_regex (which returns 1 for `bc`). `1 or 0 matches 0` = 1 while `(1 or 0) matches 0` = 0, and `0 and 0 matches 0` = 0 while `(0 and 0) matches 0` = 1: `matches` (like `equals`/`contains`/`matches_glob`) binds tighter than `and`/`or`. Rows 17/19 repeat the shape with matches_glob/equals: same result.

## PERF-1 — TMM regex event timing (slot 4)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. 4 TMM threads.

| Variant | Status |
| --- | --- |
| Tracing correctness check (all operations, /api/health and /other) | measured |
| Timing: empty baseline, getter-only, starts_with, matches_regex, regexp bool, regexp -inline capture, regexp bool same capture pattern; hit + miss | measured (2 runs; run2 had no other slot virtuals) |

### Variants (rule body inside `when HTTP_REQUEST { … }`, with rule-level `timing on`)
| name | body |
| --- | --- |
| p1_base | *(empty)* |
| p1_getter | `set s [HTTP::path]` (an added control, not part of the runbook) |
| p1_sw | `set r [expr {[HTTP::path] starts_with "/api/"}]` |
| p1_mr | `set r [expr {[HTTP::path] matches_regex {^/api/}}]` |
| p1_rb | `set r [regexp {^/api/} [HTTP::path]]` |
| p1_ri | `set r [regexp -inline {^(/api/)([a-z]+)$} [HTTP::path]]` |
| p1_rbc | `set r [regexp {^(/api/)([a-z]+)$} [HTTP::path]]` (paired boolean, same capture pattern) |
All variants loaded without error, and every batch had failures 0 and aborts 0.

### Tracing check (rule bnc4_p_trace, one request each, operand `set p [HTTP::path]`; `catch` code then result)
- `/api/health`: sw 0 `1`; mr 0 `1`; rb 0 `1`; ri 0 `{/api/health /api/ health}`; rbc 0 `1`
- `/other`: sw 0 `0`; mr 0 `0`; rb 0 `0`; ri 0 `{}`; rbc 0 `0`

### Measurement method (PERF-1 and PERF-2)
- Virtual `bnc4_vs` 192.168.9.24:19924, `tcp http`, no pool. Rules: the measured rule (priority 500, rule-level `timing on`, one `when HTTP_REQUEST { BODY }`), then `bnc4_p_resp` (`when HTTP_REQUEST priority 900 { HTTP::respond 200 content ok X-TMM [TMM::cmp_unit] }`, no timing). The measured rule is swapped with `tmsh modify ltm virtual bnc4_vs rules { … }`. All rules were loaded once before the series, so "first" is the rule's first execution after load.
- Client (dev): python `http.client`, **one keep-alive TCP connection per batch**, GET `/api/health` (or `/other` for miss), 20 ms sleep between requests. One connection, so one TMM per batch (TMM taken from `X-TMM`).
- Per batch: `tmsh reset-stats ltm rule <rule>`, wait 2.5 s, traffic, wait 3.5 s, then read `tmsh show ltm rule <rule> raw`. Counters update about 1–2 s late; a read straight after traffic still showed the previous values.
- Batch sequence for each variant: `first` (1 request), `warm1..3` (16 requests each), and for PERF-1 also `miss` (16 × `/other`). The baseline `p1_base` (empty handler) alternates between variants.
- Units: CPU cycles (`CPU Cycles on Executing`, Average/Maximum/Minimum), event `HTTP_REQUEST`. Host CPU is an Intel Core Ultra 7 265K, and the VE reports `cpu MHz 3878.4` with 4 vCPU.
- **Counter scope:** the counters are aggregated over 4 TMMs. Only aggregated values are exposed: `tmsh show ltm rule`, REST `/stats` and `tmctl rule_stat` give identical aggregated rows, and no per-TMM row exists. `total-executions` is the sum across TMMs. `Minimum` was 0 in every read, including single-execution reads where avg = max, so it is not usable. An aggregation probe ran 3 × 8 requests on separate connections without a reset. When later batches ran on other TMMs, `Average` stayed at the first TMM's value, and it changed only once (8071 → 25051) when tmm3 joined. This matches Average = max of the per-TMM averages, but the probe does not prove it. Each batch here runs on one TMM after a reset, so its `Average` is that batch's mean per execution. Total cycles were not exposed. avg × executions is only an estimate.
- Concurrency: before each batch, `tmsh -q list ltm virtual one-line | grep -c 'bnc[123]_'` was recorded per row. run1 is the first pass. In run1, 2 rows had 2 and 13 rows had 1. In run2, every one of the 104 rows was 0, so other slots' virtuals were absent. TMM had restarted at 13:07:40–13:09:18 appliance time, before either run. That restart is unrelated to these rules; see the report.
- Noise: the spread between warm batches of the same variant is large, up to 3–7×, for example `p1_ri` 91675 / 17482 / 32662. Most variant differences are smaller than that spread. Medians are shown, but the raw rows are authoritative.

### Results (raw counters after each batch; reset before each batch, so post = delta)

#### run1 (21:12:39–21:20:03 client clock UTC; other slots' bnc1-3 virtuals present at batch start: values [0, 1, 2], counts 0:45, 1:13, 2:2)

| # | variant | batch | path | TMM | exec | avg | max | min | fail |
|---|---|---|---|---|---|---|---|---|---|
| 1 | p1_base | first | /api/health | ? | 1 | 9860 | 9860 | 0 | 0 |
| 2 | p1_base | warm1 | /api/health | ? | 16 | 4277 | 10912 | 0 | 0 |
| 3 | p1_base | warm2 | /api/health | ? | 16 | 3975 | 8391 | 0 | 0 |
| 4 | p1_base | warm3 | /api/health | ? | 16 | 5798 | 11182 | 0 | 0 |
| 5 | p1_base | miss | /other | ? | 16 | 4992 | 9583 | 0 | 0 |
| 6 | p1_sw | first | /api/health | ? | 1 | 64462 | 64462 | 0 | 0 |
| 7 | p1_sw | warm1 | /api/health | ? | 16 | 21438 | 57980 | 0 | 0 |
| 8 | p1_sw | warm2 | /api/health | ? | 16 | 37199 | 84838 | 0 | 0 |
| 9 | p1_sw | warm3 | /api/health | ? | 16 | 11680 | 63218 | 0 | 0 |
| 10 | p1_sw | miss | /other | ? | 16 | 6308 | 58869 | 0 | 0 |
| 11 | p1_base | first | /api/health | ? | 1 | 10417 | 10417 | 0 | 0 |
| 12 | p1_base | warm1 | /api/health | ? | 16 | 4868 | 12581 | 0 | 0 |
| 13 | p1_base | warm2 | /api/health | ? | 16 | 5488 | 17063 | 0 | 0 |
| 14 | p1_base | warm3 | /api/health | ? | 16 | 1825 | 9218 | 0 | 0 |
| 15 | p1_base | miss | /other | ? | 16 | 664 | 9677 | 0 | 0 |
| 16 | p1_mr | first | /api/health | ? | 1 | 70257 | 70257 | 0 | 0 |
| 17 | p1_mr | warm1 | /api/health | ? | 16 | 28507 | 76283 | 0 | 0 |
| 18 | p1_mr | warm2 | /api/health | ? | 16 | 21100 | 74296 | 0 | 0 |
| 19 | p1_mr | warm3 | /api/health | ? | 16 | 23644 | 61998 | 0 | 0 |
| 20 | p1_mr | miss | /other | ? | 16 | 19572 | 65814 | 0 | 0 |
| 21 | p1_base | first | /api/health | ? | 1 | 8074 | 8074 | 0 | 0 |
| 22 | p1_base | warm1 | /api/health | ? | 16 | 2496 | 7963 | 0 | 0 |
| 23 | p1_base | warm2 | /api/health | ? | 16 | 2658 | 8381 | 0 | 0 |
| 24 | p1_base | warm3 | /api/health | ? | 16 | 4757 | 12772 | 0 | 0 |
| 25 | p1_base | miss | /other | ? | 16 | 4175 | 10619 | 0 | 0 |
| 26 | p1_rb | first | /api/health | ? | 1 | 52540 | 52540 | 0 | 0 |
| 27 | p1_rb | warm1 | /api/health | ? | 16 | 11185 | 56725 | 0 | 0 |
| 28 | p1_rb | warm2 | /api/health | ? | 16 | 24933 | 55940 | 0 | 0 |
| 29 | p1_rb | warm3 | /api/health | ? | 16 | 41004 | 63016 | 0 | 0 |
| 30 | p1_rb | miss | /other | ? | 16 | 7205 | 57838 | 0 | 0 |
| 31 | p1_base | first | /api/health | ? | 1 | 9572 | 9572 | 0 | 0 |
| 32 | p1_base | warm1 | /api/health | ? | 16 | 2137 | 10062 | 0 | 0 |
| 33 | p1_base | warm2 | /api/health | ? | 16 | 6389 | 11692 | 0 | 0 |
| 34 | p1_base | warm3 | /api/health | ? | 16 | 4066 | 11942 | 0 | 0 |
| 35 | p1_base | miss | /other | ? | 16 | 4418 | 10311 | 0 | 0 |
| 36 | p1_ri | first | /api/health | ? | 1 | 293385 | 293385 | 0 | 0 |
| 37 | p1_ri | warm1 | /api/health | ? | 16 | 105615 | 258408 | 0 | 0 |
| 38 | p1_ri | warm2 | /api/health | ? | 16 | 41048 | 134688 | 0 | 0 |
| 39 | p1_ri | warm3 | /api/health | ? | 16 | 39029 | 111876 | 0 | 0 |
| 40 | p1_ri | miss | /other | ? | 16 | 25947 | 251110 | 0 | 0 |
| 41 | p1_base | first | /api/health | ? | 1 | 8762 | 8762 | 0 | 0 |
| 42 | p1_base | warm1 | /api/health | ? | 16 | 2982 | 9348 | 0 | 0 |
| 43 | p1_base | warm2 | /api/health | ? | 16 | 2542 | 9294 | 0 | 0 |
| 44 | p1_base | warm3 | /api/health | ? | 16 | 2246 | 9270 | 0 | 0 |
| 45 | p1_base | miss | /other | ? | 16 | 2718 | 8672 | 0 | 0 |
| 46 | p1_rbc | first | /api/health | ? | 1 | 80519 | 80519 | 0 | 0 |
| 47 | p1_rbc | warm1 | /api/health | ? | 16 | 22849 | 80921 | 0 | 0 |
| 48 | p1_rbc | warm2 | /api/health | ? | 16 | 25427 | 85934 | 0 | 0 |
| 49 | p1_rbc | warm3 | /api/health | ? | 16 | 39025 | 70593 | 0 | 0 |
| 50 | p1_rbc | miss | /other | ? | 16 | 66534 | 113102 | 0 | 0 |
| 51 | p1_base | first | /api/health | ? | 1 | 9070 | 9070 | 0 | 0 |
| 52 | p1_base | warm1 | /api/health | ? | 16 | 3317 | 13879 | 0 | 0 |
| 53 | p1_base | warm2 | /api/health | ? | 16 | 2348 | 10993 | 0 | 0 |
| 54 | p1_base | warm3 | /api/health | ? | 16 | 3291 | 9341 | 0 | 0 |
| 55 | p1_base | miss | /other | ? | 16 | 4318 | 11880 | 0 | 0 |
| 56 | p1_getter | first | /api/health | ? | 1 | 70984 | 70984 | 0 | 0 |
| 57 | p1_getter | warm1 | /api/health | ? | 16 | 19072 | 50914 | 0 | 0 |
| 58 | p1_getter | warm2 | /api/health | ? | 16 | 27213 | 53118 | 0 | 0 |
| 59 | p1_getter | warm3 | /api/health | ? | 16 | 43580 | 66581 | 0 | 0 |
| 60 | p1_getter | miss | /other | ? | 16 | 12840 | 55047 | 0 | 0 |

| variant | first-invocation cycles | warm batch avgs (16 each) | median warm | miss avg (/other) |
|---|---|---|---|---|
| p1_base | 9860, 10417, 8074, 9572, 8762, 9070 | 4277, 3975, 5798, 4868, 5488, 1825, 2496, 2658, 4757, 2137, 6389, 4066, 2982, 2542, 2246, 3317, 2348, 3291 | 3304 | 4992, 664, 4175, 4418, 2718, 4318 |
| p1_sw | 64462 | 21438, 37199, 11680 | 21438 | 6308 |
| p1_mr | 70257 | 28507, 21100, 23644 | 23644 | 19572 |
| p1_rb | 52540 | 11185, 24933, 41004 | 24933 | 7205 |
| p1_ri | 293385 | 105615, 41048, 39029 | 41048 | 25947 |
| p1_rbc | 80519 | 22849, 25427, 39025 | 25427 | 66534 |
| p1_getter | 70984 | 19072, 27213, 43580 | 27213 | 12840 |

#### run2 (21:27:07–21:34:33 client clock UTC; other slots' bnc1-3 virtuals present at batch start: values [0], counts 0:60)

| # | variant | batch | path | TMM | exec | avg | max | min | fail |
|---|---|---|---|---|---|---|---|---|---|
| 1 | p1_base | first | /api/health | ['2'] | 1 | 9666 | 9666 | 0 | 0 |
| 2 | p1_base | warm1 | /api/health | ['0'] | 16 | 3054 | 10062 | 0 | 0 |
| 3 | p1_base | warm2 | /api/health | ['1'] | 16 | 3445 | 11193 | 0 | 0 |
| 4 | p1_base | warm3 | /api/health | ['2'] | 16 | 2472 | 8807 | 0 | 0 |
| 5 | p1_base | miss | /other | ['3'] | 16 | 3896 | 8789 | 0 | 0 |
| 6 | p1_sw | first | /api/health | ['0'] | 1 | 62151 | 62151 | 0 | 0 |
| 7 | p1_sw | warm1 | /api/health | ['0'] | 16 | 12005 | 92761 | 0 | 0 |
| 8 | p1_sw | warm2 | /api/health | ['0'] | 16 | 14270 | 73062 | 0 | 0 |
| 9 | p1_sw | warm3 | /api/health | ['0'] | 16 | 13100 | 61858 | 0 | 0 |
| 10 | p1_sw | miss | /other | ['2'] | 16 | 11027 | 61441 | 0 | 0 |
| 11 | p1_base | first | /api/health | ['0'] | 1 | 8259 | 8259 | 0 | 0 |
| 12 | p1_base | warm1 | /api/health | ['0'] | 16 | 4756 | 9975 | 0 | 0 |
| 13 | p1_base | warm2 | /api/health | ['1'] | 16 | 2799 | 8878 | 0 | 0 |
| 14 | p1_base | warm3 | /api/health | ['0'] | 16 | 4349 | 16972 | 0 | 0 |
| 15 | p1_base | miss | /other | ['2'] | 16 | 1681 | 10872 | 0 | 0 |
| 16 | p1_mr | first | /api/health | ['3'] | 1 | 66260 | 66260 | 0 | 0 |
| 17 | p1_mr | warm1 | /api/health | ['1'] | 16 | 18937 | 74399 | 0 | 0 |
| 18 | p1_mr | warm2 | /api/health | ['2'] | 16 | 14394 | 77027 | 0 | 0 |
| 19 | p1_mr | warm3 | /api/health | ['0'] | 16 | 63107 | 82268 | 0 | 0 |
| 20 | p1_mr | miss | /other | ['0'] | 16 | 36288 | 72203 | 0 | 0 |
| 21 | p1_base | first | /api/health | ['0'] | 1 | 11722 | 11722 | 0 | 0 |
| 22 | p1_base | warm1 | /api/health | ['0'] | 16 | 3820 | 8915 | 0 | 0 |
| 23 | p1_base | warm2 | /api/health | ['1'] | 16 | 2403 | 9333 | 0 | 0 |
| 24 | p1_base | warm3 | /api/health | ['0'] | 16 | 1843 | 8484 | 0 | 0 |
| 25 | p1_base | miss | /other | ['2'] | 16 | 2839 | 12667 | 0 | 0 |
| 26 | p1_rb | first | /api/health | ['2'] | 1 | 117487 | 117487 | 0 | 0 |
| 27 | p1_rb | warm1 | /api/health | ['2'] | 16 | 14233 | 52742 | 0 | 0 |
| 28 | p1_rb | warm2 | /api/health | ['1'] | 16 | 29550 | 86093 | 0 | 0 |
| 29 | p1_rb | warm3 | /api/health | ['3'] | 16 | 19904 | 63030 | 0 | 0 |
| 30 | p1_rb | miss | /other | ['1'] | 16 | 23998 | 70001 | 0 | 0 |
| 31 | p1_base | first | /api/health | ['1'] | 1 | 10363 | 10363 | 0 | 0 |
| 32 | p1_base | warm1 | /api/health | ['0'] | 16 | 3735 | 13495 | 0 | 0 |
| 33 | p1_base | warm2 | /api/health | ['1'] | 16 | 2166 | 8145 | 0 | 0 |
| 34 | p1_base | warm3 | /api/health | ['0'] | 16 | 4373 | 12298 | 0 | 0 |
| 35 | p1_base | miss | /other | ['0'] | 16 | 4592 | 11436 | 0 | 0 |
| 36 | p1_ri | first | /api/health | ['3'] | 1 | 108016 | 108016 | 0 | 0 |
| 37 | p1_ri | warm1 | /api/health | ['1'] | 16 | 91675 | 115906 | 0 | 0 |
| 38 | p1_ri | warm2 | /api/health | ['1'] | 16 | 17482 | 107017 | 0 | 0 |
| 39 | p1_ri | warm3 | /api/health | ['3'] | 16 | 32662 | 109118 | 0 | 0 |
| 40 | p1_ri | miss | /other | ['0'] | 16 | 19608 | 62558 | 0 | 0 |
| 41 | p1_base | first | /api/health | ['2'] | 1 | 9805 | 9805 | 0 | 0 |
| 42 | p1_base | warm1 | /api/health | ['3'] | 16 | 2676 | 12615 | 0 | 0 |
| 43 | p1_base | warm2 | /api/health | ['0'] | 16 | 2716 | 8888 | 0 | 0 |
| 44 | p1_base | warm3 | /api/health | ['2'] | 16 | 4071 | 14302 | 0 | 0 |
| 45 | p1_base | miss | /other | ['2'] | 16 | 3347 | 10510 | 0 | 0 |
| 46 | p1_rbc | first | /api/health | ['1'] | 1 | 80424 | 80424 | 0 | 0 |
| 47 | p1_rbc | warm1 | /api/health | ['0'] | 16 | 10660 | 69070 | 0 | 0 |
| 48 | p1_rbc | warm2 | /api/health | ['2'] | 16 | 22939 | 73813 | 0 | 0 |
| 49 | p1_rbc | warm3 | /api/health | ['0'] | 16 | 73419 | 114843 | 0 | 0 |
| 50 | p1_rbc | miss | /other | ['1'] | 16 | 45039 | 87127 | 0 | 0 |
| 51 | p1_base | first | /api/health | ['1'] | 1 | 10768 | 10768 | 0 | 0 |
| 52 | p1_base | warm1 | /api/health | ['3'] | 16 | 3922 | 13223 | 0 | 0 |
| 53 | p1_base | warm2 | /api/health | ['2'] | 16 | 10979 | 17168 | 0 | 0 |
| 54 | p1_base | warm3 | /api/health | ['3'] | 16 | 2028 | 10112 | 0 | 0 |
| 55 | p1_base | miss | /other | ['2'] | 16 | 1869 | 8266 | 0 | 0 |
| 56 | p1_getter | first | /api/health | ['0'] | 1 | 62176 | 62176 | 0 | 0 |
| 57 | p1_getter | warm1 | /api/health | ['2'] | 16 | 24816 | 57094 | 0 | 0 |
| 58 | p1_getter | warm2 | /api/health | ['0'] | 16 | 19217 | 59237 | 0 | 0 |
| 59 | p1_getter | warm3 | /api/health | ['3'] | 16 | 13837 | 45597 | 0 | 0 |
| 60 | p1_getter | miss | /other | ['3'] | 16 | 7339 | 48320 | 0 | 0 |

| variant | first-invocation cycles | warm batch avgs (16 each) | median warm | miss avg (/other) |
|---|---|---|---|---|
| p1_base | 9666, 8259, 11722, 10363, 9805, 10768 | 3054, 3445, 2472, 4756, 2799, 4349, 3820, 2403, 1843, 3735, 2166, 4373, 2676, 2716, 4071, 3922, 10979, 2028 | 3250 | 3896, 1681, 2839, 4592, 3347, 1869 |
| p1_sw | 62151 | 12005, 14270, 13100 | 13100 | 11027 |
| p1_mr | 66260 | 18937, 14394, 63107 | 18937 | 36288 |
| p1_rb | 117487 | 14233, 29550, 19904 | 19904 | 23998 |
| p1_ri | 108016 | 91675, 17482, 32662 | 32662 | 19608 |
| p1_rbc | 80424 | 10660, 22939, 73419 | 22939 | 45039 |
| p1_getter | 62176 | 24816, 19217, 13837 | 19217 | 7339 |

Interpretation: a first execution after load cost 52k–293k cycles, against 8k–12k for the empty baseline. Every non-empty warm variant had a median of 13k–41k cycles, against about 3.3k for the empty baseline. `set s [HTTP::path]` alone had warm medians of 27k and 19k. The differences between starts_with, matches_regex and regexp are within the batch-to-batch spread on this VE. `regexp -inline` with captures had the highest median in both runs.

## HTTP-1 — whole query vs named extraction

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. bnc2_vs 192.168.9.24:19922, profiles tcp + http, SNAT automap, pool -> python echo backend dev:19962 (returns exact request line, headers in order, body). HTTP/1.1 both sides, rule in HTTP_REQUEST, no other rules. Raw log: raw/HTTP-1.txt.

Status: measured (all 7 targets accepted; no rejection at load, no getter error: every probe rc=0). Repeat count 1 per target.

Minimal rule (generated, one `probe` per getter, all in HTTP_REQUEST):
```
set rc [catch {GETTER} v]; log local0. "FU2|H1|<case> <pre|post> <label>|rc=$rc|<$v> len=[string length $v]"
```
Getters: `HTTP::uri`, `HTTP::uri -normalized`, `HTTP::query`, `HTTP::query -normalized`, `URI::query [HTTP::uri]`, `URI::query [HTTP::uri -normalized]`, and `URI::query [HTTP::uri] NAME` / `URI::query [HTTP::uri -normalized] NAME` for NAME in k, blank, plus, encoded, missing. 'pre' = before any setter, 'post' = after setter (none for T0-T6). Raw targets were sent over a raw socket (`GET <target> HTTP/1.1\r\nHost: h\r\nX-Fu-Case: Tn\r\nX-Fu-Mode: none\r\nConnection: close\r\n\r\n`); backend saw the target unchanged for T0-T6 (REQLINE column).

### Part 1: getters on unmodified requests (pre == post on every row; empty string shown as `` with (empty))

| getter | T0 `/lab` | T1 `/lab?` | T2 `/lab?k=` | T3 `/lab?k` | T4 `/lab?k=one&k=two&blank=` | T5 `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb` | T6 `/lab?k=a%2520b` |
|---|---|---|---|---|---|---|---|
| uri | `/lab` | `/lab?` | `/lab?k=` | `/lab?k` | `/lab?k=one&k=two&blank=` | `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb` | `/lab?k=a%2520b` |
| uri-n | `/lab` | `/lab?` | `/lab?k=` | `/lab?k` | `/lab?k=one&k=two&blank=` | `/lab;v%3D1?k=a%20b&plus=a%20b&encoded=a%2Bb` | `/lab?k=a%2520b` |
| query | `` (empty) | `` (empty) | `k=` | `k` | `k=one&k=two&blank=` | `k=a%20b&plus=a+b&encoded=a%2Bb` | `k=a%2520b` |
| query-n | `` (empty) | `` (empty) | `k=` | `k` | `k=one&k=two&blank=` | `k=a%20b&plus=a%20b&encoded=a%2Bb` | `k=a%2520b` |
| URIq(uri) | `` (empty) | `` (empty) | `k=` | `k` | `k=one&k=two&blank=` | `k=a%20b&plus=a+b&encoded=a%2Bb` | `k=a%2520b` |
| URIq(uri-n) | `` (empty) | `` (empty) | `k=` | `k` | `k=one&k=two&blank=` | `k=a%20b&plus=a%20b&encoded=a%2Bb` | `k=a%2520b` |
| URIq(uri) k | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `one` | `a%20b` | `a%2520b` |
| URIq(uri-n) k | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `one` | `a%20b` | `a%2520b` |
| URIq(uri) blank | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) |
| URIq(uri-n) blank | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) |
| URIq(uri) plus | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `a+b` | `` (empty) |
| URIq(uri-n) plus | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `a%20b` | `` (empty) |
| URIq(uri) encoded | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `a%2Bb` | `` (empty) |
| URIq(uri-n) encoded | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `a%2Bb` | `` (empty) |
| URIq(uri) missing | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) |
| URIq(uri-n) missing | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) | `` (empty) |
| backend REQLINE | `GET /lab HTTP/1.1` | `GET /lab? HTTP/1.1` | `GET /lab?k= HTTP/1.1` | `GET /lab?k HTTP/1.1` | `GET /lab?k=one&k=two&blank= HTTP/1.1` | `GET /lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb HTTP/1.1` | `GET /lab?k=a%2520b HTTP/1.1` |

### Part 2: after `HTTP::query {k=three&k=four}` (setq) and `HTTP::query {}` (setq0)
Setter completion rc=0, result empty string in every row. 'saved' = `set pre_uri [HTTP::uri]; set pre_q [HTTP::query]` before the setter, re-read after (unchanged in every row, as expected for a Tcl variable). 'post' columns are fresh getter reads after the setter.

| case | saved uri / query | post uri | post uri -normalized | post query | post URIq(uri) k | post URIq(uri-n) k | post plus / encoded (uri) | backend REQLINE |
|---|---|---|---|---|---|---|---|---|
| T1setq (orig `/lab?`) | `/lab?` / `` | `/lab?k=three&k=four` | `/lab?k=three&k=four` | `k=three&k=four` | `three` | `three` | `` (empty) / `` (empty) | `GET /lab?k=three&k=four HTTP/1.1` |
| T2setq (orig `/lab?k=`) | `/lab?k=` / `k=` | `/lab?k=three&k=four` | `/lab?k=three&k=four` | `k=three&k=four` | `three` | `three` | `` (empty) / `` (empty) | `GET /lab?k=three&k=four HTTP/1.1` |
| T4setq (orig `/lab?k=one&k=two&blank=`) | `/lab?k=one&k=two&blank=` / `k=one&k=two&blank=` | `/lab?k=three&k=four` | `/lab?k=three&k=four` | `k=three&k=four` | `three` | `three` | `` (empty) / `` (empty) | `GET /lab?k=three&k=four HTTP/1.1` |
| T5setq (orig `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb`) | `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb` / `k=a%20b&plus=a+b&encoded=a%2Bb` | `/lab;v=1?k=three&k=four` | `/lab;v%3D1?k=three&k=four` | `k=three&k=four` | `three` | `three` | `` (empty) / `` (empty) | `GET /lab;v=1?k=three&k=four HTTP/1.1` |
| T1setq0 (orig `/lab?`) | `/lab?` / `` | `/lab?` | `/lab?` | `` (empty) | `` (empty) | `` (empty) | `` (empty) / `` (empty) | `GET /lab? HTTP/1.1` |
| T2setq0 (orig `/lab?k=`) | `/lab?k=` / `k=` | `/lab?` | `/lab?` | `` (empty) | `` (empty) | `` (empty) | `` (empty) / `` (empty) | `GET /lab? HTTP/1.1` |
| T4setq0 (orig `/lab?k=one&k=two&blank=`) | `/lab?k=one&k=two&blank=` / `k=one&k=two&blank=` | `/lab?` | `/lab?` | `` (empty) | `` (empty) | `` (empty) | `` (empty) / `` (empty) | `GET /lab? HTTP/1.1` |
| T5setq0 (orig `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb`) | `/lab;v=1?k=a%20b&plus=a+b&encoded=a%2Bb` / `k=a%20b&plus=a+b&encoded=a%2Bb` | `/lab;v=1?` | `/lab;v%3D1?` | `` (empty) | `` (empty) | `` (empty) | `` (empty) / `` (empty) | `GET /lab;v=1? HTTP/1.1` |

### Observations (facts)
- `HTTP::uri` includes a bare `?` (`/lab?` -> `/lab?`) while `HTTP::query` is empty for `/lab`, `/lab?`; the empty query is indistinguishable via `HTTP::query` / `URI::query`, only `HTTP::uri` shows the `?`.
- `HTTP::query` returns the string after the first `?` raw (percent-escapes and `+` untouched); `-normalized` rewrites `+` to `%20` (`plus=a+b` -> `plus=a%20b`) but keeps `%2B`, `%20`, `%2520` as sent. `HTTP::uri -normalized` on T5 also encodes the path parameter `;v=1` -> `;v%3D1`.
- `URI::query <uri>` without a name returns the whole query string (same as `HTTP::query`); with a name it returns the first value for duplicates (`k=one&k=two` -> `one`), value is NOT percent-decoded (`k=a%20b` -> `a%20b`, `plus=a+b` -> `a+b`, `encoded=a%2Bb` -> `a%2Bb`, `a%2520b` -> `a%2520b`); with the normalized URI `plus` -> `a%20b`.
- Empty value (`k=`, `blank=`), valueless key (`k`) and missing key all return the empty string (len 0) with rc=0; they are indistinguishable.
- `HTTP::query {k=three&k=four}` on T1, T2, T4, T5 (T0 with no `?` and T3 not run) replaces the query in place: `/lab?` -> `/lab?k=three&k=four`; on T5 `/lab;v=1?...` -> `/lab;v=1?k=three&k=four` (path and `;v=1` preserved). `HTTP::query {}` leaves a trailing `?` (`/lab?k=` -> `/lab?`, T5 -> `/lab;v=1?`), URI::query `k` then empty. Backend received the rewritten target (REQLINE column).
- Duplicate precedence: first occurrence (`k=one`) in this build, both raw and normalized URI; after setter `k=three`.

## HTTP-2 — path boundaries, normalization, snapshots

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. bnc2_vs :19922, tcp + http, SNAT automap, echo backend dev:19962. HTTP/1.1, rule in HTTP_REQUEST. Raw log raw/HTTP-2.txt (SENT/RECV bytes per request included). Repeat count 1.

Status: step 1 measured; step 2 (absolute form, class match vs GROUP-1 literal prefix group `bnc2_dg_a`: `/api/ -> base`, `/api/v2/ -> specific`, `/other/ -> other`, `/empty/`) measured; `OPTIONS *` measured (accepted by profile, rule ran, forwarded); step 3 measured. No parser rejection before the rule ran in any row; every probe rc=0.

Rule (generated): getters `HTTP::uri`, `HTTP::path`, `HTTP::query` (each raw and `-normalized`), `URI::decode [HTTP::path]`, `URI::decode [HTTP::query]`, `URI::decode [HTTP::uri]`; decisions `expr {SRC starts_with "/api/"}` (prefix), `expr {SRC ends_with "/health"}` (suffix), `expr {SRC equals "/api/health"}` (exact) and `class match SRC starts_with bnc2_dg_a` / `class match -name ...` with SRC in {`[HTTP::path]`, `[HTTP::path -normalized]`, `[HTTP::uri]`, `[HTTP::uri -normalized]`}. Each logged as `FU2|H2|<case> <label>|rc=$rc|<$v> len=...`. The six saved values are read before the optional setter and logged after it (`saved`); the same getters are read again after (`post`).

Raw request: `<line> HTTP/1.1\r\nHost: h\r\nX-Fu-Case: <case>\r\nX-Fu-Mode: none\r\nConnection: close\r\n\r\n` (Host `api.example.test` for S2_abs).

### Step 1+2: getters and decisions (before any setter)

| probe | S1_0 `/api/health` | S1_1 `/api;v=1/health?x=1` | S1_2 `/api%2fhealth?x=1` | S1_3 `/api/./health?x=1` | S1_4 `/api//health?x=1` | S2_abs `http://api.example.test/api/health?x=1` | S2_opt `* (OPTIONS)` |
|---|---|---|---|---|---|---|---|
| method/host | `GET h` | `GET h` | `GET h` | `GET h` | `GET h` | `GET api.example.test` | `OPTIONS h` |
| pre uri | `/api/health` | `/api;v=1/health?x=1` | `/api%2fhealth?x=1` | `/api/./health?x=1` | `/api//health?x=1` | `http://api.example.test/api/health?x=1` | `*` |
| pre uri-n | `/api/health` | `/api;v%3D1/health?x=1` | `/api/health?x=1` | `/api/health?x=1` | `/api/health?x=1` | `http://api.example.test/api/health?x=1` | `*` |
| pre path | `/api/health` | `/api;v=1/health` | `/api%2fhealth` | `/api/./health` | `/api//health` | `/api/health` | `*` |
| pre path-n | `/api/health` | `/api;v%3D1/health` | `/api/health` | `/api/health` | `/api/health` | `/api/health` | `*` |
| pre query | `` | `x=1` | `x=1` | `x=1` | `x=1` | `x=1` | `` |
| pre query-n | `` | `x=1` | `x=1` | `x=1` | `x=1` | `x=1` | `` |
| pre dec(path) | `/api/health` | `/api;v=1/health` | `/api/health` | `/api/./health` | `/api//health` | `/api/health` | `*` |
| pre dec(query) | `` | `x=1` | `x=1` | `x=1` | `x=1` | `x=1` | `` |
| pre dec(uri) | `/api/health` | `/api;v=1/health?x=1` | `/api/health?x=1` | `/api/./health?x=1` | `/api//health?x=1` | `http://api.example.test/api/health?x=1` | `*` |
| dec path prefix | `1` | `0` | `0` | `1` | `1` | `1` | `0` |
| dec path suffix | `1` | `1` | `0` | `1` | `1` | `1` | `0` |
| dec path exact | `1` | `0` | `0` | `0` | `0` | `1` | `0` |
| cm path | `1` | `0` | `0` | `1` | `1` | `1` | `0` |
| cm-name path | `/api/` | `` | `` | `/api/` | `/api/` | `/api/` | `` |
| dec path-n prefix | `1` | `0` | `1` | `1` | `1` | `1` | `0` |
| dec path-n suffix | `1` | `1` | `1` | `1` | `1` | `1` | `0` |
| dec path-n exact | `1` | `0` | `1` | `1` | `1` | `1` | `0` |
| cm path-n | `1` | `0` | `1` | `1` | `1` | `1` | `0` |
| cm-name path-n | `/api/` | `` | `/api/` | `/api/` | `/api/` | `/api/` | `` |
| dec uri prefix | `1` | `0` | `0` | `1` | `1` | `0` | `0` |
| dec uri suffix | `1` | `0` | `0` | `0` | `0` | `0` | `0` |
| dec uri exact | `1` | `0` | `0` | `0` | `0` | `0` | `0` |
| cm uri | `1` | `0` | `0` | `1` | `1` | `0` | `0` |
| cm-name uri | `/api/` | `` | `` | `/api/` | `/api/` | `` | `` |
| dec uri-n prefix | `1` | `0` | `1` | `1` | `1` | `0` | `0` |
| dec uri-n suffix | `1` | `0` | `0` | `0` | `0` | `0` | `0` |
| dec uri-n exact | `1` | `0` | `0` | `0` | `0` | `0` | `0` |
| cm uri-n | `1` | `0` | `1` | `1` | `1` | `0` | `0` |
| cm-name uri-n | `/api/` | `` | `/api/` | `/api/` | `/api/` | `` | `` |
| backend REQLINE | `GET /api/health HTTP/1.1` | `GET /api;v=1/health?x=1 HTTP/1.1` | `GET /api%2fhealth?x=1 HTTP/1.1` | `GET /api/./health?x=1 HTTP/1.1` | `GET /api//health?x=1 HTTP/1.1` | `GET http://api.example.test/api/health?x=1 HTTP/1.1` | `OPTIONS * HTTP/1.1` |

(`dec <src> prefix/suffix/exact` = the three policy decisions as 1/0; `cm` = `class match` boolean vs bnc2_dg_a with starts_with; `cm-name` = `class match -name`.)

### Step 3: saved values vs setter (request `GET /api/health?x=1`; absolute-form row uses `http://api.example.test/api/health?x=1`)

| case | setter | saved (uri / uri-n / path / path-n / query / query-n) | post uri | post uri-n | post path | post path-n | post query | post query-n | backend REQLINE |
|---|---|---|---|---|---|---|---|---|---|
| S3_none | none | `/api/health?x=1` / `/api/health?x=1` / `/api/health` / `/api/health` / `x=1` / `x=1` | `/api/health?x=1` | `/api/health?x=1` | `/api/health` | `/api/health` | `x=1` | `x=1` | `GET /api/health?x=1 HTTP/1.1` |
| S3_path | `HTTP::path {/api/v2}` | `/api/health?x=1` / `/api/health?x=1` / `/api/health` / `/api/health` / `x=1` / `x=1` | `/api/v2?x=1` | `/api/v2?x=1` | `/api/v2` | `/api/v2` | `x=1` | `x=1` | `GET /api/v2?x=1 HTTP/1.1` |
| S3_uri | `HTTP::uri {/api/v2?x=2}` | `/api/health?x=1` / `/api/health?x=1` / `/api/health` / `/api/health` / `x=1` / `x=1` | `/api/v2?x=2` | `/api/v2?x=2` | `/api/v2` | `/api/v2` | `x=2` | `x=2` | `GET /api/v2?x=2 HTTP/1.1` |
| S3_query | `HTTP::query {x=2}` | `/api/health?x=1` / `/api/health?x=1` / `/api/health` / `/api/health` / `x=1` / `x=1` | `/api/health?x=2` | `/api/health?x=2` | `/api/health` | `/api/health` | `x=2` | `x=2` | `GET /api/health?x=2 HTTP/1.1` |
| S3_abs_path | `HTTP::path {/api/v2}` (absolute form) | `http://api.example.test/api/health?x=1` / `http://api.example.test/api/health?x=1` / `/api/health` / `/api/health` / `x=1` / `x=1` | `http://api.example.test/api/v2?x=1` | `http://api.example.test/api/v2?x=1` | `/api/v2` | `/api/v2` | `x=1` | `x=1` | `GET http://api.example.test/api/v2?x=1 HTTP/1.1` |

### Observations (facts)
- `HTTP::path` returns the target path without `?query`, raw: it keeps `;v=1`, `%2f`, `/./` and `//` exactly as sent; `-normalized` gives `/api;v%3D1/health`, `/api/health` (for `%2f` -> `/`, `/./` and `//` collapsed). Query is `x=1` in all, and `-normalized` does not change it for these inputs.
- Policy kinds on raw `HTTP::path`: prefix `/api/` true for `/api/health`, `/api/./health`, `/api//health`; false for `/api;v=1/health` and `/api%2fhealth`. Suffix `/health` true for all but `/api%2fhealth`. Exact `/api/health` true only for `/api/health` (raw) but true for `/api%2fhealth`, `/api/./health`, `/api//health` after `-normalized` (`/api;v=1/health` normalized is `/api;v%3D1/health`, still false).
- `HTTP::uri` contains the query, so suffix and exact `/health` tests on it are false whenever `?x=1` is present (prefix still true); path and uri are not interchangeable for suffix/exact.
- `URI::decode` of raw `/api%2fhealth` gives `/api/health` (decoded is a different value from `-normalized` only for `;`).
- Absolute form: `HTTP::uri` (raw and normalized) is the full `http://api.example.test/api/health?x=1` (38 chars), while `HTTP::path` is `/api/health` and `HTTP::host` is `api.example.test`; any prefix/exact/class decision on `HTTP::uri` is 0/miss (class match on uri: 0, `-name` empty), on `HTTP::path` same as origin form. Backend received the absolute-form request line unchanged.
- `OPTIONS *`: accepted, rule ran; `HTTP::uri`, `HTTP::path` (raw and normalized) all `*` (len 1), query empty; all prefix/suffix/exact/class decisions 0. Backend received `OPTIONS * HTTP/1.1`.
- Class match uses starts_with record (`/api/` -> base): matches wherever the prefix test is true and returns name `/api/` (len 5).
- Setters: `HTTP::path {/api/v2}` changes only the path (query kept: `/api/v2?x=1`), also in absolute form (`http://api.example.test/api/v2?x=1`); `HTTP::uri {/api/v2?x=2}` replaces path and query; `HTTP::query {x=2}` changes only the query. Backend target matches the fresh getters in every case. Saved values (Tcl variables) are unchanged by the setter; fresh getters reflect the mutation immediately within the same event (no re-parse needed). `uri-n` after setter equals `uri` here (inputs are already normal).

## HTTP-3 — authority and duplicate headers

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. bnc2_vs 192.168.9.24:19922, tcp + http profiles, SNAT automap, pool -> echo backend dev:19962 (HTTP/1.1 both sides). Rule in HTTP_REQUEST / HTTP_RESPONSE. Raw log raw/HTTP-3.txt (SENT/RECV bytes). Repeat count 1.

Status: host rows measured; request-side duplicate header measured; response-side duplicate header measured (backend emitted `X-Lab-Value: first` then `x-lab-value: last`); insertion rows measured; HTTP/2 `:authority` comparison `unavailable` (not run in this slot; STATE-3 slot covers HTTP/2).

Rule: `probe` wrapper `set rc [catch {CMD} v]; log local0. "FU2|H3|<case> <label>|rc=$rc|<$v> len=[string length $v]"`; all rc=0. Raw request: `GET /h3 HTTP/1.1\r\nHost: <H>\r\nX-Fu-Case: Hn\r\nX-Fu-Mode: none\r\nConnection: close\r\n\r\n`.

### Host (cell: `value` (char length))

| client Host header | HTTP::host | HTTP::header value Host | HTTP::header Host | string trim [HTTP::host] | string trim [hdr Host] | string tolower [HTTP::host] | string tolower [hdr Host] | backend saw `Host:` |
|---|---|---|---|---|---|---|---|---|
| `api.example.test` | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` (16) | `api.example.test` |
| `API.example.test:8080` | `API.example.test:8080` (21) | `API.example.test:8080` (21) | `API.example.test:8080` (21) | `API.example.test:8080` (21) | `API.example.test:8080` (21) | `api.example.test:8080` (21) | `api.example.test:8080` (21) | `API.example.test:8080` |
| `api.example.test.` | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` (17) | `api.example.test.` |
| `192.0.2.42:8080` | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` (15) | `192.0.2.42:8080` |
| `[2001:db8::1]:8080` | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` (18) | `[2001:db8::1]:8080` |

Control row: Host `h` (every other case) gives `HTTP::host` = `h` (len 1).

### Duplicate headers (`HTTP::header value|<shorthand>|values|count` on `X-Lab-Value` and `x-lab-value`; `-lc` rows use the lower-case name; `missing-*` use `X-Lab-Missing`; `names` = `HTTP::header names`)

Request fixtures: client sent `X-Lab-Value: first\r\nx-LAB-value: last\r\n` (DUPREQ, INSREQ) or `X-Lab-Value: first` only (INSREQ1). Response fixtures: client sent `X-Emit-Dup: 1`; backend answered `X-Lab-Value: first\r\nx-lab-value: last` (DUPRESP, INSRESP) or no such header (INSRESP0). `ins` = `HTTP::header insert X-Lab-Value ins` between the pre and post reads.

#### Request side

| command | DUPREQ pre | INSREQ pre | INSREQ post-insert | INSREQ1 pre (single) | INSREQ1 post-insert |
|---|---|---|---|---|---|
| value | `last` | `last` | `ins` | `first` | `ins` |
| short | `last` | `last` | `ins` | `first` | `ins` |
| values | `first last` | `first last` | `first last ins` | `first` | `first ins` |
| count | `2` | `2` | `3` | `1` | `2` |
| value-lc | `last` | `last` | `ins` | `first` | `ins` |
| values-lc | `first last` | `first last` | `first last ins` | `first` | `first ins` |
| count-lc | `2` | `2` | `3` | `1` | `2` |
| missing-value | `` | `` | `` | `` | `` |
| missing-short | `` | `` | `` | `` | `` |
| missing-values | `` | `` | `` | `` | `` |
| missing-count | `0` | `0` | `0` | `0` | `0` |
| names | `Host X-Fu-Case X-Fu-Mode X-Lab-Value x-LAB-value Connection` | `Host X-Fu-Case X-Fu-Mode X-Lab-Value x-LAB-value Connection` | `Host X-Fu-Case X-Fu-Mode X-Lab-Value x-LAB-value Connection X-Lab-Value` | `Host X-Fu-Case X-Fu-Mode X-Lab-Value Connection` | `Host X-Fu-Case X-Fu-Mode X-Lab-Value Connection X-Lab-Value` |

#### Response side

| command | DUPRESP pre | INSRESP pre | INSRESP post-insert |
|---|---|---|---|
| value | `last` | `last` | `ins` |
| short | `last` | `last` | `ins` |
| values | `first last` | `first last` | `first last ins` |
| count | `2` | `2` | `3` |
| value-lc | `last` | `last` | `ins` |
| values-lc | `first last` | `first last` | `first last ins` |
| count-lc | `2` | `2` | `3` |
| missing-value | `` | `` | `` |
| missing-short | `` | `` | `` |
| missing-values | `` | `` | `` |
| missing-count | `0` | `0` | `0` |
| names | `Content-Type Content-Length X-Lab-Value x-lab-value` | `Content-Type Content-Length X-Lab-Value x-lab-value` | `Content-Type Content-Length X-Lab-Value x-lab-value X-Lab-Value` |

Last INSRESP0 (no backend header) segment (pre / post-insert): see raw; pre `value`=`` count=0, after insert `value`=`ins`, `count`=1.

Client-observed response headers (raw): DUPRESP `Content-Type..., X-Lab-Value: first, x-lab-value: last` (backend order and casing preserved); INSRESP adds `X-Lab-Value: ins` at the end; INSRESP0 `X-Lab-Value: ins`. Backend saw request duplicates forwarded in original order and casing (DUPREQ: HDR `X-Lab-Value: first`, `x-LAB-value: last`); INSREQ forwarded those plus appended `X-Lab-Value: ins` last.

### Observations (facts)
- `HTTP::host` returns the Host header verbatim (case, port, trailing dot, IPv6 brackets preserved); it equals `HTTP::header value Host`. `string trim` is a no-op on all five; `string tolower` only changes `API.example.test:8080`. Backend received Host byte-identical.
- Duplicates: the header-name lookup is case-insensitive (`X-Lab-Value` and `x-lab-value` give the same results). `HTTP::header value` and the shorthand return the LAST occurrence (`last`), `HTTP::header values` returns all in message order (`first last`, list), `count` = 2, `names` lists both with original casing. Same on request and response side. Missing header: value/shorthand/values empty string rc=0, count `0`.
- Insertion appends after existing occurrences: after `insert`, value/shorthand return `ins` (new last), `values` = `first last ins`, count 3; with a single original header `first`, value `ins`, values `first ins`, count 2. Insert on a response with no header yields count 1.
- HTTP/2 `:authority`: unavailable in this slot.

## HTTP-3 addendum — HTTP/2 `:authority` comparison (slot 1)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (+GTM provisioned; not involved). Runs ~13:58–14:01 PST 2026-12-07.

| Variant | Status |
| --- | --- |
| HTTP/2 client, `:authority` only, 5 values | measured (2 reps) |
| HTTP/2 client, `:authority api.example.test` + conflicting `host: other.example.test` | measured (2 reps) |
| HTTP/2 client, `:authority` + identical `host` | measured (2 reps) |
| HTTP/1.1 control (same rule minus `HTTP2::stream`, same 5 Host values) | measured (2 reps) |
| Same rule (with `HTTP2::stream`) on a tcp+http (no http2) virtual | rejected at load (see below) |

### Setup (slot 4's STATE-3 client-side H2 stack)
- `bnc1_vs` 192.168.9.24:19921: `/Common/tcp {}`, `bnc1_cssl { context clientside }` (`defaults-from /Common/clientssl renegotiation disabled`), `/Common/http {}`, `bnc1_h2 { context clientside }` (`defaults-from /Common/http2`); pool `bnc1_pool` → dev 192.168.9.80:19961 (python HTTP/1.1 echo, `/var/tmp/bnc1_echo.py`, returns `X-BE-Host` = every received `Host` value joined by ` || `, `X-BE-Hcount`, and the full header list in the body). SNAT automap. Rule `bnc1_h`, default priority.
- HTTP/1.1 control `bnc1_vs1` 192.168.9.24:19931 `/Common/tcp {} /Common/http {}`, same pool, rule `bnc1_h1` = `bnc1_h` with the `HTTP2::stream` line replaced by `set sc - ; set sid -`.
  First attempt with the identical rule on bnc1_vs1: `01071912:3: HTTP2::stream in rule (/Common/bnc1_h) requires an associated HTTP2 profile on the virtual-server (/Common/bnc1_vs1).` / `Unexpected Error: Loading configuration process failed.` (rc 1, even inside `catch`).
- Client: python `h2` 4.4.1 (venv on dev), TLS ALPN `h2` (selected `h2` every run), one connection and one stream (sid 1) per request, `validate_outbound_headers=False`, headers in this order: `:method GET`, `:path /h2`, `:scheme https`, `:authority <A>`, [`host <H>`], `x-lab-marker <mk>`. HTTP/1.1 control: raw `GET /h1 HTTP/1.1\r\nHost: <A>\r\nX-Lab-Marker: <mk>\r\nConnection: close\r\n\r\n`.

Rule (HTTP_REQUEST part shown; HTTP_RESPONSE logs `[HTTP::header value X-BE-Host]`):
```tcl
set mk [HTTP::header value X-Lab-Marker]
set h [HTTP::host]; set hv [HTTP::header value Host]; set hs [HTTP::header values Host]; set hc [HTTP::header count Host]
set sc [catch {HTTP2::stream} sid]
log local0. "FU1|H|$mk|REQ|ver=[HTTP::version]|stream=$sc/$sid|host=<$h>([string length $h])|hval=<$hv>(...)|hcount=$hc|hvalues=<$hs>|trim_host=<[string trim $h]>(...)|lower_host=<[string tolower $h]>|trim_hval=..|lower_hval=..|names=<[HTTP::header names]>"
```

### Results (identical in both reps; cell = value (char length))

| client `:authority` (H2) | `HTTP::host` | `HTTP::header value Host` | `count Host` | `values Host` | `string trim [HTTP::host]` | `string tolower [HTTP::host]` | backend-observed `Host:` | HTTP/1.1 control (Host header) |
|---|---|---|---|---|---|---|---|---|
| `api.example.test` | `api.example.test` (16) | `api.example.test` (16) | 1 | `api.example.test` | same (16) | `api.example.test` | `api.example.test` | identical in every column |
| `API.example.test:8080` | `API.example.test:8080` (21) | same (21) | 1 | same | same (21) | `api.example.test:8080` | `API.example.test:8080` | identical |
| `api.example.test.` | `api.example.test.` (17) | same (17) | 1 | same | same (17) | `api.example.test.` | `api.example.test.` | identical |
| `192.0.2.42:8080` | `192.0.2.42:8080` (15) | same (15) | 1 | same | same (15) | `192.0.2.42:8080` | `192.0.2.42:8080` | identical |
| `[2001:db8::1]:8080` | `[2001:db8::1]:8080` (18) | same (18) | 1 | `{[2001:db8::1]:8080}` (list-quoted) | same (18) | `[2001:db8::1]:8080` | `[2001:db8::1]:8080` | identical (incl. `{…}` in `values`) |

Other fields, H2 rows: `HTTP::version` = `2.0`, `HTTP2::stream` = 0/`1`, `HTTP::header names` = `Host x-lab-marker` (the `:authority` pseudo-header appears as a header named `Host`, placed first; no `:authority`/pseudo-header names). HTTP/1.1 rows: version `1.1`, names `Host X-Lab-Marker Connection`. Backend request line for H2 rows: `GET /h2 HTTP/1.1`, headers `['Host: <A>', 'x-lab-marker: <mk>']` (lower-case name preserved, `Host` emitted first, exactly one `Host`). All responses 200; client received the backend body.

#### `:authority` with an explicit `host` field

| client sends | `HTTP::host` | `value Host` | `count Host` | `names` | backend `Host:` (count) |
|---|---|---|---|---|---|
| `:authority api.example.test` + `host other.example.test` | `other.example.test` (18) | `other.example.test` | **1** | `Host x-lab-marker` | `other.example.test` (1) |
| `:authority api.example.test` + `host api.example.test` | `api.example.test` (16) | `api.example.test` | 1 | `Host x-lab-marker` | `api.example.test` (1) |
Conflict was accepted (200, no RST_STREAM/GOAWAY); the `host` field won and `:authority` was not visible to the rule or forwarded.

Interpretation: on the client-side HTTP/2 → server-side HTTP/1.1 path, `HTTP::host` returns the `:authority` text verbatim (case, port, trailing dot, brackets kept; `string trim` no-op; `string tolower` only changes the upper-case row), identical to the HTTP/1.1 Host header, and the backend receives the same string as `Host`; an explicit `host` field overrides `:authority`.

Note: the HTTP/1.1 client lines show `TIMEOUT` after the full response because the echo backend does not close after `Connection: close`; responses were complete (Content-Length matched).

Raw: raw/HTTP-3-H2.txt (both reps, H2 then H1 per rep). Scripts: slot1/h.py, slot1/bnc1_h2c.py, slot1/bnc1_h1c.py, slot1/bnc1_echo.py.

## STATE-1 — Response commitment and cached headers across handlers (slot 3)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Virtual `bnc3_vs` 192.168.9.24:19923, profiles `tcp {} http {}`, SNAT automap,
pool `bnc3_pool` → dev 192.168.9.80:19963 (python raw-socket HTTP/1.1 echo; returns raw target, X-Mark, body, backend conn ID).
Client: python raw socket on dev, HTTP/1.1, two serial requests on one connection, then close. Run 2026-12-07 ~13:01 PST.

| Variant | Status |
| --- | --- |
| P1 distinct priorities A=100, B=900, attach `{ bnc3_a bnc3_b }` × respond / redirect / forward | measured (2 reps each) |
| P2 equal priorities 500/500, attach `{ bnc3_a bnc3_b }` × respond / redirect / forward | measured (2 reps each) |
| P3 equal priorities 500/500, attach `{ bnc3_b bnc3_a }` × respond / redirect / forward | measured (2 reps each) |
| P4 inverted priorities A=900, B=100, attach `{ bnc3_a bnc3_b }` × respond / redirect / forward | measured (2 reps each) |
| `HTTP::path` read in `HTTP_RESPONSE` (first draft of rule B) | rejected at load |

### Rules

Rule A (`PA` = priority under test):

```tcl
when CLIENT_ACCEPTED priority PA { set a_n 0 }
when HTTP_REQUEST priority PA {
    incr a_n
    set p [HTTP::path]
    log local0. "FU3|S1 A HTTP_REQUEST_pre t=[clock clicks -milliseconds] cp=[TCP::client_port] a_n=$a_n mark=[HTTP::header value X-Mark] path=$p hr=[HTTP::has_responded]"
    switch -- $p {
        /respond { set rc [catch {HTTP::respond 200 content "lab respond"} r] }
        /redirect { set rc [catch {HTTP::redirect "http://lab.example.test/redir"} r] }
        default { set rc none ; set r {} }
    }
    log local0. "FU3|S1 A HTTP_REQUEST_post t=[clock clicks -milliseconds] cp=[TCP::client_port] a_n=$a_n action_rc=$rc res=<$r> hr=[HTTP::has_responded]"
    return
}
```

Rule B (`PB` = priority under test):

```tcl
when CLIENT_ACCEPTED priority PB { set b_n 0 }
when HTTP_REQUEST priority PB {
    incr b_n
    set c1 [catch {HTTP::header value X-Mark} r1]
    set c2 [catch {HTTP::header X-Mark} r2]
    set c3 [catch {HTTP::has_responded} r3]
    set c4 [catch {HTTP::path} r4]
    set c5 [catch {HTTP::uri} r5]
    set c6 [catch {clientside} r6]
    log local0. "FU3|S1 B HTTP_REQUEST t=... cp=... b_n=$b_n hval=$c1<$r1> hshort=$c2<$r2> has_responded=$c3<$r3> path=$c4<$r4> uri=$c5<$r5> clientside=$c6<$r6>"
}
when HTTP_RESPONSE priority PB {
    set c1 [catch {HTTP::header value X-BE-Mark} r1]
    set c3 [catch {HTTP::has_responded} r3]
    set c5 [catch {HTTP::status} r5]
    set c6 [catch {clientside} r6]
    log local0. "FU3|S1 B HTTP_RESPONSE t=... cp=... b_n=$b_n be_mark=$c1<$r1> has_responded=$c3<$r3> status=$c5<$r5> clientside=$c6<$r6>"
}
```

Load rejection (first draft also had `set c4 [catch {HTTP::path} r4]` inside `HTTP_RESPONSE`), rc=1, exact:
`01070151:3: Rule [/Common/bnc3_b] error: /Common/bnc3_b:15: error: [command is not valid in current event context (HTTP_RESPONSE)][HTTP::path]`
(`catch` does not suppress the compile-time event-context check.) Raw: raw/STATE-1-loadreject-HTTP_RESPONSE-path.txt.

### Input

Per connection: `GET /<act> HTTP/1.1\r\nHost: lab\r\nX-Mark: <cfg>-<act>-r<rep>-1\r\n\r\n`, read response, then
`GET /next HTTP/1.1\r\nHost: lab\r\nX-Mark: <cfg>-<act>-r<rep>-2\r\n\r\n`, read response, close. `<act>` ∈ `respond`, `redirect`, `fwd`.

### Ordered traces (identical in both reps of every config; `t` deltas ≤ 2 ms within a request)

Request 1 when A acts (`/respond` or `/redirect`):

| Config | Handler order request 1 | B's reads request 1 |
| --- | --- | --- |
| P1 A100/B900, attach a b | A_pre `hr=0` → A_post `action_rc=0 res=<> hr=1` → B HTTP_REQUEST | see "after" row |
| P2 A500/B500, attach a b | A_pre → A_post `hr=1` → B | "after" row |
| P3 A500/B500, attach b a | B → A_pre `hr=0` → A_post `hr=1` | "before" row |
| P4 A900/B100, attach a b | B → A_pre `hr=0` → A_post `hr=1` | "before" row |

- B **after** A's respond/redirect: `hval=1<Can't call after responding - ERR_NOT_SUPPORTED (line 1)>`,
  `hshort=1<same>`, `has_responded=0<1>`, `path=1<Can't call after responding - ERR_NOT_SUPPORTED (line 1)>`,
  `uri=1<same>`, `clientside=0<1>`. Error text in errorInfo continues `invoked from within "HTTP::header value X-Mark"` etc.
- B **before** A: `hval=0<mark-1>`, `hshort=0<mark-1>`, `has_responded=0<0>`, `path=0</respond>` (or `/redirect`), `uri=0</respond>`, `clientside=0<1>`.
- B `HTTP_RESPONSE` for request 1: **absent** in all respond/redirect runs (no backend response; local response does not raise HTTP_RESPONSE).
- Request 2 (`/next`, same connection) in every config: A_pre `hr=0` → A_post `action_rc=none hr=0`, B HTTP_REQUEST `hval=0<mark-2> hshort=0<mark-2> has_responded=0<0> path=0</next> uri=0</next>` (order per config), then B HTTP_RESPONSE `be_mark=0<mark-2> has_responded=0<0> status=0<200> clientside=0<0>`.

Forward (`/fwd`) runs, all configs: request 1 A_pre/A_post `hr=0`, B `hval=0<mark-1> … has_responded=0<0> path=0</fwd>`,
then B HTTP_RESPONSE `be_mark=0<mark-1> has_responded=0<0> status=0<200> clientside=0<0>`; request 2 same pattern. Handler order follows
the same priority/attachment rule as above (P1/P2: A then B; P3/P4: B then A).

Interpretation: lower priority number runs first; at equal priority attachment order decides. After a local response in an earlier handler,
`HTTP::has_responded` is readable (1) but `HTTP::header`, `HTTP::path`, `HTTP::uri` throw `Can't call after responding - ERR_NOT_SUPPORTED`
(catchable). The next request on the connection sees its own fresh state (flag 0, own marker).

### Client and backend

| Act | Client response 1 | Backend request 1 | Response 2 / backend |
| --- | --- | --- | --- |
| respond | `HTTP/1.0 200 OK`, `Server: BigIP`, `Connection: Keep-Alive`, `Content-Length: 11`, body `lab respond` | not received (no server connection opened) | `HTTP/1.1 200 OK` echo of `/next` mark-2; backend saw it on a new server connection, n=1 |
| redirect | `HTTP/1.0 302 Moved Temporarily`, `Location: http://lab.example.test/redir`, `Server: BigIP`, `Connection: Keep-Alive`, `Content-Length: 0` | not received | same as above |
| fwd | `HTTP/1.1 200 OK` echo, X-BE-Mark mark-1 | received `GET /fwd` mark-1, n=1 | echo of mark-2; same backend conn, n=2 |

No TCL errors logged (all reads caught); no resets. Repeat count: 2 per config × act (24 connections, 48 requests). Raw: raw/STATE-1.txt.

## STATE-2 — HTTP collection thresholds and generations (slot 3)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Virtual `bnc3_vs` 192.168.9.24:19923, `tcp {} http {}`, SNAT automap, pool → dev
192.168.9.80:19963 python raw-socket HTTP/1.1 echo. Client: python raw socket on dev, HTTP/1.1, one request per connection.
Rules attached `{ bnc3_c1 bnc3_c2 }`, c1 handlers at priority 100, c2 at priority 900 (fixed for every pair). Run ~13:03 PST.

| Variant | Status |
| --- | --- |
| Request side: single 2, single 4, pairs 4→4, 2→4, 4→2, 4→3 | measured (2 reps) |
| Response side: same six | measured (2 reps) |
| Short body (2 of collect 4): implicit vs early explicit release, request and response | measured (2 reps) |
| Re-arm `HTTP::collect 2` after release in first data event + no-rearm control, both sides | measured (2 reps) |
| Extra: re-arm with 3 / 4, with and without prior release, both sides | measured (1 rep) |

### Rules (thresholds come from request headers so one load covers all rows; `$n` is an integer string)

bnc3_c1 (abridged; the response handlers mirror the request ones with `X-RC1`, `rs_ev`, `HTTP_RESPONSE[_DATA]`):

```tcl
when HTTP_REQUEST priority 100 {
    set mk [HTTP::header value X-Mark] ; set mode [HTTP::header value X-Mode]
    set rq_ev 0 ; set rs_ev 0 ; set guard 0
    set rc1 [HTTP::header value X-RC1]
    set n [HTTP::header value X-C1]
    if {$n ne ""} {
        set c [catch {HTTP::collect $n} r] ; log ... "collect=$n rc=$c res=<$r>"
        if {$mode eq "early"} { set c [catch {HTTP::release} r] ; log ... "early_release rc=$c res=<$r>" }
    }
}
when HTTP_REQUEST_DATA priority 100 {
    incr rq_ev
    log ... "gen=$rq_ev len=[HTTP::payload length] bytes=<[HTTP::payload]> guard=$guard"
    # rearm/norearm runs (first data event only):
    #   set c [catch {HTTP::release} r] ; log release
    #   rearm:  set guard 1 ; set c [catch {HTTP::collect 2} r] ; log rearm_collect
    # extra runs (mode relN / norelN): optional release, then set guard 1 ; catch {HTTP::collect N}
}
```

bnc3_c2: `when HTTP_REQUEST priority 900 { … if {$n2 ne ""} { set c [catch {HTTP::collect $n2} r] ; log } }`, plus
`HTTP_REQUEST_DATA priority 900` logging `len`/`bytes` (and the same on the response side with `X-RC2`). Full source in slot3/s2.py.

### Input

- Request side: `POST /echo HTTP/1.1\r\nHost: lab\r\nContent-Length: 4\r\nX-C1: a\r\n[X-C2: b\r\n]X-Mark: m\r\n\r\nab`, wait 1500 ms, send `cd`, read (5 s timeout).
- Response side: `GET /split?gap=1500 …X-RC1/X-RC2…` — backend sends headers (`Content-Length: 4`) + `ab`, sleeps 1500 ms, sends `cd`.
- Short body: request `Content-Length: 2` body `ab` (single send); response `GET /resp2` → backend `Content-Length: 2` body `ab`.

### Results (identical in both reps)

Δ = data-event `clock clicks -milliseconds` minus the collecting handler's clicks.

| Row | Collect calls (rc, result) | Data events (handler: gen, len, bytes, Δ) | Backend / client |
| --- | --- | --- | --- |
| REQ single 2 | c1 `2` → 0 `<>` | c1 gen1 len2 `ab` Δ0; c2 len2 `ab` | backend got headers+`ab` immediately, `cd` 1.5 s later; body `abcd`; client 200 at +1502 ms |
| REQ single 4 | c1 `4` → 0 | c1 gen1 len4 `abcd` Δ1500; c2 len4 | backend got headers+`abcd` in one read after `cd`; 200 |
| REQ 4→4 | c1 `4` → 0; c2 `4` → **1 `ERR_ARG (line 1)`** | one event: c1 len4 `abcd` Δ1500; c2 len4 | backend `abcd`; 200 |
| REQ 2→4 | c1 `2` → 0; c2 `4` → 0 | one event: c1 gen1 len4 `abcd` Δ1500; c2 len4 | backend `abcd` (single read); 200 |
| REQ 4→2 | c1 `4` → 0; c2 `2` → 1 `ERR_ARG (line 1)` | one event: c1 len4 Δ1500; c2 len4 | backend `abcd`; 200 |
| REQ 4→3 | c1 `4` → 0; c2 `3` → 1 `ERR_ARG (line 1)` | one event: c1 len4 Δ1500; c2 len4 | backend `abcd`; 200 |
| RSP single 2 | c1 `2` → 0 | c1 gen1 len2 `ab` Δ0; c2 len2 | client 200 body `abcd` at +1503 ms |
| RSP single 4 | c1 `4` → 0 | c1 len4 `abcd` Δ1500; c2 len4 | client body `abcd` |
| RSP 4→4 | c1 0; c2 `4` → 1 `ERR_ARG (line 1)` | one event len4 Δ1500 (both handlers) | client `abcd` |
| RSP 2→4 | c1 `2` → 0; c2 `4` → 0 | one event len4 `abcd` Δ1500 | client `abcd` |
| RSP 4→2 | c2 `2` → 1 `ERR_ARG (line 1)` | one event len4 Δ1500 | client `abcd` |
| RSP 4→3 | c2 `3` → 1 `ERR_ARG (line 1)` | one event len4 Δ1500 | client `abcd` |
| REQ short, implicit | c1 `4` → 0 (clen=2) | c1 gen1 len2 `ab` Δ0; c2 len2 | backend body `ab` clen 2; client 200 at +2 ms |
| REQ short, early `HTTP::release` in HTTP_REQUEST | collect 0; `early_release rc=0 res=<>` | **no** HTTP_REQUEST_DATA (absent, both handlers) | backend body `ab`; 200 |
| RSP short, implicit | c1 `4` → 0 (clen=2) | c1 gen1 len2 `ab` Δ0; c2 len2 | client body `ab` |
| RSP short, early release | collect 0; release 0 `<>` | no HTTP_RESPONSE_DATA (absent) | client body `ab` |
| REQ rearm (collect 2; in gen1: release, guard=1, `HTTP::collect 2`) | release rc=0 `<>`; re-arm **rc=1 `ERR_ARG (line 1)`** | gen1 only (c1 len2 `ab`; c2, running after c1's release, still len2 `ab`); no gen2 | backend got `ab` at once, `cd` 1.5 s later; body `abcd`; 200 |
| REQ norearm (release only) | release rc=0 | gen1 only (same as above) | same as rearm |
| RSP rearm / norearm | same as request side (`ERR_ARG (line 1)` on re-arm 2) | gen1 only, len2 `ab` | client body `abcd` |

Extra re-arm amounts (collect 2 first, action in gen1; 1 rep, both sides identical):

| Mode | Calls in gen1 | gen2 | Backend (request side) |
| --- | --- | --- | --- |
| rel4: `HTTP::release` then `HTTP::collect 4` | release 0 `<>`; collect 4 → 0 `<>`; `[HTTP::payload length]` after = 2 | gen2 len4 `abcd` (guard=1) Δ1500 after gen1; c2 also len4 | headers+`abcd` in one read after `cd` (the released `ab` was not forwarded) |
| norel4: `HTTP::collect 4` (no release) | 0; length after 2 | gen2 len4 `abcd` | same |
| norel3 | 0 | gen2 len4 `abcd` (all 4 bytes had arrived) | same |
| rel3 | release 0; collect 3 → 0 | gen2 len4 `abcd` | same |

Interpretation: a later `HTTP::collect` in the same generation must exceed the outstanding threshold (equal value also raises `ERR_ARG`); a caught
failure leaves the original collection in place. Re-arming from the data handler only works with a length larger than what is already
buffered (cumulative), and payload stays accumulated (`abcd`, not `cd`) in gen2; a release followed by a successful re-arm did not forward the
first bytes. A short completed body fires the data event with the available bytes; an early release in the collecting handler cancels the
data event. No client timeouts, no resets, no TCL errors. Raw: raw/STATE-2.txt, raw/STATE-2-rearm-extra.txt.

## STATE-3 — Concurrent HTTP/2 streams (slot 4)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. 4 TMM threads (tmm0..tmm3, one process).

| Variant | Status |
| --- | --- |
| Load: `HTTP::uri` / `HTTP::host` in `HTTP_RESPONSE` | rejected at load |
| Client HTTP/2, server HTTP/1.1 — overlapping streams (A held, B in HTTP_REQUEST during A) | measured (overlap achieved, 3 runs) |
| Client HTTP/2, server HTTP/1.1 — 4-stream overlap/reuse (A,B,C,D) | measured |
| Client HTTP/2, server HTTP/1.1 — serial streams, fresh connection, HTTP/1.1 serial baseline | measured |
| Client HTTP/2, server HTTP/1.1 — local response on A, B forwards (both orders) | measured |
| Client HTTP/2, server HTTP/2 (h2c, `activation-modes { always }` + `httprouter`) — overlap, serial, local response | measured |
| Server HTTP/2 with default `activation-modes { alpn }`, no serverssl | rejected at load |

### Setup
- Virtual `bnc4_vs` 192.168.9.24:19924: `tcp`, `bnc4_cssl` (clientside; `defaults-from clientssl renegotiation disabled`), `http`, `bnc4_h2` (`defaults-from http2`, clientside). Pool `bnc4_pool` = 192.168.9.80:19964 (python HTTP/1.1 echo; returns `X-Lab-Backend-Marker` = request `X-Lab-Marker`, `X-Lab-Conn` = backend connection id `p19964c<N>:<peer port>`; `X-Lab-Hold-Ms` delays the response). SNAT automap. One rule, priority default.
- Server-side H2 virtual `bnc4_vs2` :19934: same + `bnc4_h2s { context serverside }` (`defaults-from http2 activation-modes { always }`) + `httprouter`; pool 192.168.9.80:19974 = python `h2` h2c prior-knowledge echo (`X-Lab-Conn` = `h2p19974c<N>:<port>/s<server stream id>`).
- Client: python `h2` 4.x (venv on dev), TLS ALPN `h2` (ALPN selected `h2` every run), one TCP connection unless noted; `:authority api.example.test`, header `x-lab-marker`. HTTP/1.1 baseline: `curl -sk --http1.1` two URLs on one connection.

### Load rejections
- Rule with `catch {HTTP::uri}` and `catch {HTTP::host}` in `HTTP_RESPONSE`:
  `01070151:3: Rule [/Common/bnc4_s3] error: /Common/bnc4_s3:31: error: [command is not valid in current event context (HTTP_RESPONSE)][HTTP::host]` and `/Common/bnc4_s3:30: error: [command is not valid in current event context (HTTP_RESPONSE)][HTTP::uri]`. Replaced with `HTTP::status` and `HTTP::header value Host`.
- Server-side http2 without httprouter: `01070734:3: Configuration error: Found disallowed profile on /Common/bnc4_vs2: Not HTTP2 Profile (Only on serverside)`.
- With httprouter, default http2 activation (alpn), no serverssl: `01070734:3: Configuration error: In Virtual Server (/Common/bnc4_vs2) http2 specified activation mode requires a server ssl profile`. `activation-modes { always }` loaded.

### Minimal rule (bnc4_s3, final)
```tcl
when HTTP_REQUEST {
    set mk [HTTP::header value X-Lab-Marker]
    set sc [catch {HTTP2::stream} sid]
    set ex [info exists lab_scalar]; set sv [expr {$ex ? $lab_scalar : "-"}]
    set ae [info exists lab_arr(k)]; set av [expr {$ae ? $lab_arr(k) : "-"}]
    set hr [catch {HTTP::has_responded} hrv]
    log local0. "FU4|S3|REQ|[clock clicks -milliseconds]|tmm=[TMM::cmp_unit]|cport=[TCP::remote_port]|mk=$mk|stream=$sc/$sid|ver=[HTTP::version]|scalar_exists=$ex|scalar=$sv|arr_exists=$ae|arr=$av|has_responded=$hr/$hrv"
    set lab_scalar $mk
    set lab_arr(k) $mk
    if {[HTTP::path] starts_with "/respond"} {
        set rc [catch {HTTP::respond 200 content "local $mk\n" X-Lab-Local $mk} r]
        set hr [catch {HTTP::has_responded} hrv]
        log local0. "FU4|S3|RESPOND|...|mk=$mk|stream=$sid|rc=$rc|r=$r|has_responded=$hr/$hrv"
        return
    }
}
when HTTP_RESPONSE {
    set bm [HTTP::header value X-Lab-Backend-Marker]
    set sc [catch {HTTP2::stream} sid]
    # scalar / array read as above (no assignment)
    set c1 [catch {HTTP::header value X-Lab-Marker} r1]   ;# request header name, read in response
    set c2 [catch {HTTP::status} r2]
    set c3 [catch {HTTP::header value Host} r3]
    set hr [catch {HTTP::has_responded} hrv]
    log local0. "FU4|S3|RESP|...|backend_mk=$bm|conn=[HTTP::header value X-Lab-Conn]|stream=$sc/$sid|scalar=..|arr=..|req_mk_hdr=$c1/'$r1'|status=..|hosthdr=..|has_responded=$hr/$hrv|mk_var=$mk"
}
```

### Results — client HTTP/2, server HTTP/1.1 (bnc4_vs)
Times are TMM `clock clicks -milliseconds` relative to the first REQ in the run.

#### overlap (plan: send A `/a` hold 1500 ms; +200 ms send B `/b`; read). 3 runs, identical pattern.
| t | event | stream | scalar/arr seen before own assign | backend conn |
| --- | --- | --- | --- | --- |
| 0 | REQ A1 | `HTTP2::stream` → 0/`1` | exists 0 / 0 | c2 (new) |
| +201 | REQ B1 (A outstanding) | 0/`3` | **exists 0 / 0** | c3 (new, 2nd server conn) |
| +203 | RESP B1 | `HTTP2::stream` → **1/`ERR_NOT_SUPPORTED (line 1) invoked from within "HTTP2::stream"`** | scalar=B1 arr=B1 | c3 |
| +1502 | RESP A1 | 1/ERR_NOT_SUPPORTED | scalar=A1 arr=A1 | c2 |
- Overlap achieved: B's HTTP_REQUEST ran 201 ms after A's, before A's response (A RESP at +1502). Backend saw two server-side TCP connections, one per concurrent stream. Client got B (sid 3) at 210 ms and A (sid 1) at 1509 ms.
- In all RESP handlers: `HTTP::header value X-Lab-Marker` → 0/`''` (empty; not the request header), `HTTP::header value Host` → 0/empty, `HTTP::status` → 0/200, `HTTP::has_responded` → 0/0, local var `mk` = own stream's marker.

#### overlap4 (A hold 1500; +200 B; +200 C; wait until A done; D)
| t | event | stream | seen before assign | backend conn |
| --- | --- | --- | --- | --- |
| 0 | REQ A6 | 1 | exists 0 | c12 new |
| +201 | REQ B6 | 3 | exists 0 | c13 new |
| +202 | RESP B6 | ERR | B6 | c13 |
| +402 | REQ C6 (B done, A outstanding) | 5 | **exists 1, scalar=B6, arr=B6** | c13 (reused) |
| +402 | RESP C6 | ERR | C6 | c13 |
| +1501 | RESP A6 | ERR | A6 | c12 |
| +1904 | REQ D6 | 7 | **exists 1, scalar=A6, arr=A6** | c12 (reused) |
- Interpretation: Tcl variables live with a per-concurrent-stream context that is paired with one server-side connection; a later stream that reuses that context/server connection sees the previous occupant's variables (C saw B's, D saw A's). Concurrent streams do not see each other's.

#### serial (A then B on same connection, no overlap)
REQ A2 (sid 1, exists 0) → RESP A2 (c8) → REQ B2 (sid 3, **exists 1 scalar=A2 arr=A2**) → RESP B2 (c8, same backend conn). 1 run.

#### fresh (A on conn 1, close, B on new conn)
Both on tmm3; REQ A3 (sid 1, exists 0, backend c9) → CA new conn → REQ B3 (sid 1, **exists 0**, backend c10). 1 run.

#### h1serial (curl --http1.1, ALPN http/1.1, same virtual, one connection, both marker `H1`)
REQ 1: `HTTP2::stream` → 1/`ERR_NOT_SUPPORTED`, `HTTP::version` 1.1, exists 0 → RESP (c11) → REQ 2: exists 1 scalar=H1 → RESP (c11). Client `num_connects` 1 then 0.

#### local response
- local_A_then_B (A `/respond` and B `/b` hold 1500 sent back-to-back): REQ A4 sid 1 exists 0 → `HTTP::respond` rc=0 r='' then `HTTP::has_responded` 0/**1** → REQ B4 sid 3 (same ms) **exists 1 scalar=A4 arr=A4**, has_responded 0/**0** → RESP B4 (backend c14) has_responded 0/0, scalar=B4. Client: A4 200 `local A4` with `x-lab-local: A4`, `server: BigIP` at 8.7 ms; B4 200 from backend at 1510 ms. Backend received only B4. (A completed before B's REQ, so B reused A's context — not overlapped.)
- local_B_held_first (B `/b` hold 1500; +200 ms A `/respond`) — overlapped: REQ B5 sid 1 exists 0 → REQ A5 sid 3 **exists 0** has_responded 0/0 → RESPOND A5 rc=0, has_responded 0/1 → RESP B5 has_responded 0/0, scalar=B5. Client got A5 local at 208 ms, B5 at 1509 ms. Backend received only B5.

### Results — client HTTP/2, server HTTP/2 (bnc4_vs2, httprouter, h2c)
- ss_overlap (A hold 1500, B, C, wait, D): every REQ reported **exists 0** (A7, B7, C7, D7), including C after B completed and D after A completed. One backend h2 connection carried all four streams (server stream ids 1,3,5,7). `HTTP2::stream` in HTTP_RESPONSE returned **0/`<id>`** (1,3,5,7, equal to the client sid and the server sid in this run, so which side's id is not distinguishable). RESP scalar/arr = own marker. Cached request header read in RESP: 0/''.
- ss_serial (A8 then B8): B8 **exists 0**. Same backend h2 connection, streams 1 and 3.
- ss_local_B_held_first: REQ B9 exists 0 → REQ A9 exists 0 → RESPOND A9 rc=0 has_responded 0/1 → RESP B9 has_responded 0/0. Backend got only B9.

Interpretation: with server-side HTTP/1.1 the per-stream variable context is recycled across non-overlapping streams of the same client connection (values leak to the next stream); with server-side HTTP/2 + httprouter every stream starts with no variables. Concurrent streams were isolated in both. `HTTP::has_responded` is per stream.

Raw: raw/STATE-3-*.txt. Repeats: overlap ×3, others ×1.

## STATE-4 — Selection, attachment, retry and reselection (slot 4)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. 4 TMM threads.

| Variant | Status |
| --- | --- |
| Two serial GETs + fresh connection, without OneConnect | measured |
| Two serial GETs + fresh connection, with OneConnect `bnc4_oc` | measured |
| Once-per-connection saved-GET `HTTP::retry`, no OC / OC, + no-retry control, + 2nd GET after retry, + fresh | measured |
| `LB_FAILED` + one `LB::reselect` (bare / `pool` / `pool … member`) + no-action control | measured |

### Setup
- Virtual `bnc4_vs` 192.168.9.24:19924, profiles `tcp http` (+ `bnc4_oc` = `ltm profile one-connect … defaults-from oneconnect`), SNAT automap, pool `bnc4_pool` = 192.168.9.80:19964, monitor none. HTTP/1.1 client and server. One rule (`bnc4_s4`), default priority.
- Echo backend (python BaseHTTP, keep-alive): body + header `X-Lab-Conn: p19964c<N>:<peer port>` (N = backend accept counter, peer port = BIG-IP SNAT source port). Paths `/retry*`: first request per `X-Lab-Marker` → 503, later → 200.
- LB_FAILED virtual `bnc4_vs2` :19934 (`tcp http`, no OC), pool `bnc4_pool2` = {192.168.9.80:19964, 192.168.9.80:19974}, monitor none (both `unknown`), echo on 19974 stopped (port closed → RST). Rule selects the dead member explicitly.
- Client: `curl -s -m8 -H 'X-Lab-Marker: <run>' URL [URL2]` (two URLs = one keep-alive connection).

### Rule bnc4_s4 (abridged; every log line also carries mk/cnt)
```tcl
when CLIENT_ACCEPTED { set cnt 0; set retries 0; log local0. "FU4|S4|CLIENT_ACCEPTED|tmm=[TMM::cmp_unit]|cport=[TCP::remote_port]" }
when HTTP_REQUEST {
    incr cnt
    set pe [info exists prior_path]; set pp [expr {$pe ? $prior_path : "-"}]
    set mk "[HTTP::header value X-Lab-Marker][HTTP::path]"
    if {![info exists saved]} { set saved [HTTP::request] }
    set hr [catch {HTTP::has_responded} hrv]
    log local0. "FU4|S4|HTTP_REQUEST|...|cnt=$cnt|retries=$retries|prior_exists=$pe|prior=$pp|has_responded=$hr/$hrv|savedlen=[string length $saved]"
    set prior_path [HTTP::path]
}
when LB_SELECTED     { log local0. "FU4|S4|LB_SELECTED|...|server=[LB::server]" }
when LB_FAILED       { log local0. "FU4|S4|LB_FAILED|...|server=[LB::server]" }
when SERVER_CONNECTED { log local0. "FU4|S4|SERVER_CONNECTED|...|server=[IP::server_addr]:[TCP::server_port]|snat_port=[TCP::local_port]" }
when HTTP_RESPONSE {
    set hr [catch {HTTP::has_responded} hrv]
    log local0. "FU4|S4|HTTP_RESPONSE|...|status=[HTTP::status]|conn=[HTTP::header value X-Lab-Conn]|server=[LB::server]|has_responded=$hr/$hrv"
    if {[HTTP::status] == 503 && [string match "*/retry" $mk] && $retries == 0} {
        incr retries
        set rc [catch {HTTP::retry $saved} r]
        set hr [catch {HTTP::has_responded} hrv]
        log local0. "FU4|S4|RETRY|mk=$mk|rc=$rc|r='$r'|retries=$retries|has_responded=$hr/$hrv"
    }
}
when SERVER_CLOSED { log local0. "FU4|S4|SERVER_CLOSED|mk=$mk|cnt=$cnt" }
```

### Serial GETs and fresh connection
`has_responded` was `0/0` in every HTTP_REQUEST and HTTP_RESPONSE line. conn = backend `X-Lab-Conn`.

| Run | Ordered trace (marker, cnt, backend conn) | Client |
| --- | --- | --- |
| noOC serial `/first` | CA(tmm3) → REQ cnt1 prior_exists0 → LB_SELECTED `/Common/bnc4_pool 192.168.9.80 19964` → SERVER_CONNECTED snat 9930 → RESP c16:9930 | 200 |
| noOC serial `/second` (same client conn) | REQ cnt2 prior_exists1 prior=/first → RESP c16:9930 → SERVER_CLOSED | 200, num_connects 0 |
| noOC fresh `/second` | CA(tmm1) → REQ cnt1 prior_exists0 → LB_SELECTED → SERVER_CONNECTED snat 21565 → RESP c17 → SERVER_CLOSED | 200 |
| OC serial `/first` | CA(tmm1) → REQ cnt1 → LB_SELECTED → SERVER_CONNECTED snat 51143 → RESP c24:51143 | 200 |
| OC serial `/second` | REQ cnt2 prior=/first → **LB_SELECTED** → RESP c24 (no SERVER_CONNECTED) | 200 |
| OC fresh `/second` | CA(tmm0) → REQ cnt1 prior_exists0 → LB_SELECTED → SERVER_CONNECTED snat 45617 → RESP c25 (new: different TMM) | 200 |
With OC no SERVER_CLOSED was logged at client close (server conn pooled).

### HTTP::retry (saved `HTTP::request` from first HTTP_REQUEST, guard `retries` incremented before `HTTP::retry`)
| Run | Ordered trace | Backend | Client |
| --- | --- | --- | --- |
| noOC retry | CA(tmm2) → REQ cnt1 retries0 savedlen=112 → LB_SELECTED → SERVER_CONNECTED snat 4787 → RESP 503 c18:4787 → RETRY rc=0 r='' retries=1 has_responded 0/0 → REQ cnt2 retries1 prior=/retry → LB_SELECTED → SERVER_CONNECTED snat 48745 → SERVER_CLOSED (cnt2) → RESP 200 c19:48745 → SERVER_CLOSED | c18: `/retry` 503, CLOSE; c19: `/retry` 200 (same marker) | 200 only |
| noOC no-retry control `/retryctl` | CA → REQ → LB_SELECTED → SERVER_CONNECTED → RESP 503 c20 → SERVER_CLOSED | 1 request | 503 |
| noOC retry then `/after` same conn | as retry (c21 503 → c22 200), then REQ cnt3 retries1 prior=/retry → RESP 200 c22 (no LB_SELECTED, no SERVER_CONNECTED) → SERVER_CLOSED | c21 ×1, c22 ×2 | 200, 200 |
| noOC fresh after | CA → REQ cnt1 retries0 prior_exists0 → LB_SELECTED → SERVER_CONNECTED → RESP c23 | 1 | 200 |
| OC retry (new client conn, tmm1) | CA → REQ cnt1 → LB_SELECTED → **RESP 503 c24:51143** (pooled server conn from the earlier "OC serial" client; no SERVER_CONNECTED) → RETRY rc=0 r='' has_responded 0/0 → REQ cnt2 retries1 → LB_SELECTED → SERVER_CONNECTED snat 62589 → SERVER_CLOSED → RESP 200 c26 | c24 503 then CLOSE; c26 200 | 200 |
| OC no-retry control | CA(tmm1) → REQ → LB_SELECTED → RESP 503 **c26** (reused from previous client) → SERVER_CLOSED | c26 503, then CLOSE | 503 |
| OC retry then `/after` (tmm0) | REQ cnt1 → LB_SELECTED → RESP 503 **c25** (pooled from "OC fresh") → RETRY rc=0 → REQ cnt2 → LB_SELECTED → SERVER_CONNECTED snat 24390 → SERVER_CLOSED → RESP 200 c27 → REQ cnt3 `/after` → **LB_SELECTED** → RESP 200 c27 | c25 503 CLOSE; c27 ×2 | 200, 200 |
| OC fresh after (tmm1) | CA → REQ cnt1 → LB_SELECTED → SERVER_CONNECTED snat 31170 → RESP c28 | 1 | 200 |
- `HTTP::retry` completion: rc 0, empty result, every run. `HTTP::has_responded` 0 before and after `HTTP::retry` and in all attempts.
- Retry re-entry: HTTP_REQUEST and LB_SELECTED re-fire; `cnt` increments (2), `retries` (1) and `prior_path` persist; marker/path identical; savedlen identical. A new server connection was opened for the replay in every run (the 503 server connection was closed). The SERVER_CLOSED line for the old server conn appears after the replay's SERVER_CONNECTED, with replay-time variable values.
- With OC, a server connection opened for one client connection was reused for a later client connection on the same TMM (c24 tmm1, c25 tmm0, c26 tmm1): new client → LB_SELECTED → HTTP_RESPONSE without SERVER_CONNECTED.
- After a 503, the server connection was closed even without retry under OC (c26).

### LB_FAILED + LB::reselect (rule bnc4_s4lb)
```tcl
when CLIENT_ACCEPTED { set guard 0 }
when HTTP_REQUEST { set mk "[HTTP::header value X-Lab-Marker][HTTP::path]"; pool /Common/bnc4_pool2 member 192.168.9.80 19974 }
when LB_FAILED {
    log local0. "FU4|S4L|LB_FAILED|mk=$mk|guard=$guard|server=[LB::server]"
    if {$guard == 0} {
        switch -glob -- $mk {
            "*/bare"   { set guard 1; set rc [catch {LB::reselect} r] }
            "*/pool"   { set guard 1; set rc [catch {LB::reselect pool /Common/bnc4_pool2} r] }
            "*/member" { set guard 1; set rc [catch {LB::reselect pool /Common/bnc4_pool2 member 192.168.9.80 19964} r] }
            default    { set rc none; set r none }
        }
        log local0. "FU4|S4L|RESELECT|mk=$mk|guard=$guard|rc=$rc|r='$r'|server_after=[LB::server]"
    }
}
# + LB_SELECTED, SERVER_CONNECTED, HTTP_RESPONSE log lines as in bnc4_s4
```
| Variant | Ordered trace | Backend | Client |
| --- | --- | --- | --- |
| none (control, ×3) | CA → REQ → LB_SELECTED `bnc4_pool2 …19974` → LB_FAILED `…19974` → (no action) | nothing (19974 closed) | curl rc 56 `Recv failure: Connection reset by peer`; log `RST sent from 192.168.9.24:19934 to client, [0x313fa11:4703] {peer} TCP RST from remote system` |
| bare `LB::reselect` (×2) | … → LB_FAILED 19974 → RESELECT rc=0 r='' server_after=`…19974` → **LB_SELECTED `…19974`** (same member) → no second LB_FAILED, no SERVER_CONNECTED | nothing | RST, curl rc 56; log adds `RST sent from 192.168.9.24:61757 to 192.168.9.80:19974, [0x316de70:1480] Client side detached due to reselect` then `TCP RST from remote system` |
| `LB::reselect pool /Common/bnc4_pool2` (×1) | … → LB_FAILED 19974 → RESELECT rc=0 r='' server_after=`…19974` → LB_SELECTED `…19964` → SERVER_CONNECTED 192.168.9.80:19964 → HTTP_RESPONSE 200 c29 | 1 request (`/lbf/pool`) on new conn | 200 |
| `LB::reselect pool … member 192.168.9.80 19964` (×1) | … → LB_FAILED 19974 → RESELECT rc=0 r='' server_after=`…19974` → LB_SELECTED `…19964` → SERVER_CONNECTED → HTTP_RESPONSE 200 c30 | 1 request | 200 |
- `LB::server` inside LB_FAILED right after `LB::reselect` still reports the failed member; the new selection is visible only in the following LB_SELECTED.
- Bare `LB::reselect` after an explicit `pool … member` re-selected the same dead member; LB_FAILED did not fire for that second failure.

Raw: raw/STATE-4-noOC.txt, raw/STATE-4-OC.txt, raw/STATE-4-lb.txt, raw/STATE-4-lb-client.txt.

## STATE-5 — Timer scope across request boundaries and closure (slot 3)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Virtual `bnc3_vs` 192.168.9.24:19923, `tcp {} http {}`, SNAT automap, pool → dev
192.168.9.80:19963 python HTTP/1.1 echo (`?ms=N` delays the response). Single rule `bnc3_t`, default priority 500. Client: python raw
socket on dev, HTTP/1.1 keep-alive. Same timer delay (1000 ms) on every row. Runs ~13:07 and ~13:13 PST.

| Variant | Status |
| --- | --- |
| T1 A then B on same connection, B finished before A's timer | measured (2 reps; rep 2 re-run after TMM restart) |
| T2 A then B, B still waiting on backend when A's timer fires | measured (2 reps; rep 2 re-run) |
| T3 A only, connection held open | measured (2 reps; rep 2 re-run) |
| T4 A only, client closes 100 ms after A's response | measured 1 rep; rep 2 blocked (TMM restart, see below; not re-run) |
| T5 A's timer cancelled in A's HTTP_RESPONSE, then B | measured (2 reps; rep 2 re-run) |

### Rule

```tcl
when CLIENT_ACCEPTED { set conn_n 0 ; set cur_mark none ; log local0. "FU3|S5 CLIENT_ACCEPTED t=[clock clicks -milliseconds] cp=[TCP::client_port]" }
when HTTP_REQUEST {
    incr conn_n
    set cur_mark [HTTP::header value X-Mark]
    set act [HTTP::header value X-Timer]
    log local0. "FU3|S5 HTTP_REQUEST t=... cp=... n=$conn_n mk=$cur_mark act=$act uri=[HTTP::uri]"
    if {$act ne ""} {
        set a_tid [after 1000 [string map [list @CAP@ $cur_mark] {
            set ex [info exists cur_mark]
            set c1 [catch {HTTP::header value X-Mark} r1]
            set c2 [catch {HTTP::has_responded} r2]
            set c3 [catch {clientside} r3]
            set c4 [catch {event info} r4]
            set c5 [catch {TCP::client_port} r5]
            set c6 [catch {HTTP::uri} r6]
            log local0. "FU3|S5 CALLBACK t=[clock clicks -milliseconds] captured=@CAP@ cur_exists=$ex cur_mark=[expr {$ex ? $cur_mark : "-"}] n=$conn_n hval=$c1<$r1> has_responded=$c2<$r2> clientside=$c3<$r3> event_info=$c4<$r4> cport=$c5<$r5> uri=$c6<$r6>"
        }]]
        log local0. "FU3|S5 HTTP_REQUEST t=... n=$conn_n mk=$cur_mark scheduled id=$a_tid after_info=<[after info]>"
    }
}
when HTTP_RESPONSE {
    log local0. "FU3|S5 HTTP_RESPONSE t=... n=$conn_n mk=$cur_mark status=[HTTP::status] be=[HTTP::header value X-BE-Conn] after_info=<[after info]>"
    if {$act eq "cancel"} {
        set c [catch {after cancel $a_tid} r]
        log local0. "FU3|S5 HTTP_RESPONSE t=... cancel rc=$c res=<$r> after_info=<[after info]>"
    }
}
when SERVER_CLOSED { log local0. "FU3|S5 SERVER_CLOSED t=... n=$conn_n mk=$cur_mark" }
when CLIENT_CLOSED { log local0. "FU3|S5 CLIENT_CLOSED t=... cp=... n=$conn_n mk=$cur_mark after_info=<[after info]>" }
```

### Input

A: `GET /a HTTP/1.1\r\nHost: lab\r\nX-Mark: <V>-A-r<k>\r\nX-Timer: on|cancel\r\n\r\n`; B: `GET /b` (T2: `GET /b?ms=1500`) with
`X-Mark: <V>-B-r<k>`, sent 200 ms after A's response. Client then idles (T1/T5 2000 ms, T2 1000 ms after B's response, T3 2000 ms, T4 100 ms) and closes.

### Ordered traces (ms relative to A's HTTP_REQUEST; identical across reps)

| Row | Order | Callback |
| --- | --- | --- |
| T1 | REQ A 0 (scheduled `after#…`, `after info` lists it) → RESP A +1 (`after info` = empty) → REQ B +201 → RESP B +202 → **CALLBACK +1000** → CLIENT_CLOSED +2203 → SERVER_CLOSED +2203 | captured=A, `cur_exists=1 cur_mark=B n=2`, hval `1<No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)>`, has_responded `0<0>`, clientside `0<1>`, event_info `0<>`, cport `0<client port>`, uri `1<No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)>` |
| T2 | REQ A 0 → RESP A +0/+1 → REQ B +201 → **CALLBACK +1000** (B outstanding) → RESP B +1701 → CLIENT_CLOSED +2703 | captured=A, `cur_mark=B n=2`; header and uri reads still `1<No HTTP header is cached - ERR_NOT_SUPPORTED (line 1)>` although B's request was in progress; has_responded `0<0>`; clientside `0<1>` |
| T3 | REQ A 0 → RESP A +0/+1 → **CALLBACK +1000** → CLIENT_CLOSED +2001 | captured=A, `cur_mark=A n=1`, same caught errors / values as T1 |
| T4 (rep 1) | REQ A 0 → RESP A +1 → CLIENT_CLOSED +102 (`after_info=<after#9f8dcdc8>`, timer still listed) → SERVER_CLOSED +102 | **absent**: no CALLBACK line in the 2.5 s window or later |
| T5 | REQ A 0 (scheduled) → RESP A 0 (`after info` empty) → cancel `rc=0 res=<>` → REQ B +201 → RESP B +201 → CLIENT_CLOSED +2203 | **absent** (cancel from HTTP_RESPONSE took effect) |

`after info` in HTTP_RESPONSE returned empty in every run while A's timer was pending (it was listed in HTTP_REQUEST and in CLIENT_CLOSED);
`after cancel $a_tid` from HTTP_RESPONSE still returned 0 and suppressed the callback. Both requests in every completed run reached the
backend on one server connection (n=1, n=2) and got HTTP 200; no TCL errors.

Interpretation: the callback keeps connection variables and the client-side context (it sees the current request's marker, not a snapshot),
but never has a cached HTTP header, even while a later request is in flight; a timer pending at client close did not run.

### TMM crash (recorded only)

- Rep 2 first pass, T1 at 13:07:29 PST (TMM clicks 1796677649077, tmm1): HTTP_REQUEST and `scheduled id=after#9f8dcdc8` logged, then no
  HTTP_RESPONSE; client `TIMEOUT after 3003ms bytes_received=b''` on A and again on B. Same second: `sod: HA reports tmm NOT ready`,
  heartbeat failures for tmm..tmm3, traffic-group offline; TMM restarted ~13:08:01.
- T4 rep 2 at 13:08:12 (new tmm pid): HTTP_REQUEST logged, no `scheduled` line, client `TIMEOUT after 3003ms bytes_received=b''`.
  Core `/var/core/tmm.1.bld0.0.26.core.gz` 13:08:28; TMM restarted again ~13:08:31.
- Other slots were running at the same time; no analysis done. T2/T3/T5 rep 2 of that pass produced nothing (TMM down). Rep 2 of T1/T2/T3/T5
  was re-run at 13:13 PST with no issue; T4 was not repeated.

Raw: raw/STATE-5.txt (rep 1 + aborted rep 2), raw/STATE-5-rep2-rerun.txt.

## STATE-5 addendum — T4 "client closes with timer pending", reps 2 and 3 (slot 1)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM (+GTM provisioned since 13:50 PST; not involved). Run 14:01:57–14:02:00 PST 2026-12-07.

| Variant | Status |
| --- | --- |
| T4 A only, client closes 100 ms after A's response — rep 2 | measured |
| T4 — rep 3 | measured |

Setup: slot 3's rule `bnc3_t` byte-identical except the log tag (`FU3|` → `FU1|`), loaded as `/Common/bnc1_t` (default priority). Virtual `bnc1_tvs` 192.168.9.24:19941 `tcp {} http {}`, SNAT automap, pool `bnc1_tpool` → dev 192.168.9.80:19971 (slot 3's echo backend copied as `/var/tmp/bnc1_s5echo.py`). Client = slot 3's raw-socket client (`/var/tmp/bnc1_cli.py`), plan `[c] [send A] [read ≤3000 ms] [wait 100 ms] [close]`. Timer delay 1000 ms (same as slot 3). Input A: `GET /a HTTP/1.1\r\nHost: lab\r\nX-Mark: T4-close-after-A-A-r<k>\r\nX-Timer: on\r\n\r\n`. Script: slot1/s5.py.

### Ordered traces (TMM `clock clicks -milliseconds`, relative to HTTP_REQUEST)

| Rep | TMM | Order | Callback |
|---|---|---|---|
| 2 (`-r1` marker) | tmm1 | CLIENT_ACCEPTED 0 → HTTP_REQUEST 0 (`scheduled id=after#ae050648 after_info=<after#ae050648>`) → HTTP_RESPONSE +1 (`status=200 be=1 after_info=<>`) → CLIENT_CLOSED +102 (`after_info=<after#ae050648>`) → SERVER_CLOSED +102 | **absent** |
| 3 (`-r2` marker) | tmm2 | CLIENT_ACCEPTED 0 → HTTP_REQUEST +1 (`scheduled id=after#47275648 after_info=<after#47275648>`) → HTTP_RESPONSE +1 (`after_info=<>`) → CLIENT_CLOSED +102 (`after_info=<after#47275648>`) → SERVER_CLOSED +102 | **absent** |

Observation window: no `FU1|S5 CALLBACK` line in /var/log/ltm in the 3 s after each run nor at the final check ~25–30 s later (count 0). Client: `RESP HTTP/1.1 200 OK` at +2 ms, `CLOSE` at +102/+103 ms. Backend: one connection per rep (conn 1, conn 2), one `REQ` each, `EOF` at the client-close time (server side closed with the client). No `TCL error` lines. Same as slot 3's rep 1: a pending `after` timer is still listed by `after info` in CLIENT_CLOSED but never fires once the connection is closed.

TMM restart: none. TMM pid 22914 in every log line before and after; no new core (latest `/var/core/tmm.1.bld0.0.26.core.gz` is slot 3's 13:08 one); last `HA reports tmm NOT ready` was 13:49:39 (GTM provisioning, before this run). Total T4 reps now 3 (slot 3 rep 1 + these 2), all callback-absent.

Raw: raw/STATE-5-T4.txt.

## STATE-6 — Table timeout, lifetime and touch (slot 4)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. `tmsh show sys tmm-info`: Sys::TMM 0.0, 0.1, 0.2, 0.3 (one TMM process, 4 threads). In-rule `TMM::cmp_unit` 0–3, `TMM::cmp_count` → 4 (catch 0).

| Variant | Status |
| --- | --- |
| Main table keys (`bnc4_T`, `bnc4_T2`, `bnc4_N`, `bnc4_O`, `bnc4_R`), idle 6 s / lifetime 15 s | measured (2 runs, identical) |
| Same keys in subtable `bnc4_sub` | measured (2 runs, identical) |
| Cross-connection / cross-TMM visibility | measured (every request is a new client connection; served by varying TMMs) |

### Setup
Virtual `bnc4_vs` 192.168.9.24:19924 (`tcp http`, no pool); rule `bnc4_s6` answers each request with `HTTP::respond 200 … Connection close` and logs `FU4|S6|`. Client on dev runs a fixed schedule with `curl` (new TCP connection per request), times relative to the `/s6/set` request (client clock; TMM `clock clicks -milliseconds` agrees within ~20 ms).

### Minimal rule (operations used)
```tcl
# /s6/set
table set bnc4_$k "v_$k" 6 15
table set -subtable bnc4_sub $k "sv_$k" 6 15
# /s6/touch?k=…
table lookup bnc4_$k ;  table lookup -subtable bnc4_sub $k
# /s6/notouch?k=… and /s6/obs (observation)
table lookup -notouch bnc4_$k ;  table lookup -notouch -subtable bnc4_sub $k
table keys -subtable bnc4_sub -notouch
# /s6/remaining (key R only)
table timeout -remaining bnc4_R ; table lifetime -remaining bnc4_R
table timeout -subtable bnc4_sub -remaining R ; table lifetime -subtable bnc4_sub -remaining R
table timeout bnc4_R ; table lifetime bnc4_R
# /s6/del
table delete bnc4_$k ; table delete -subtable bnc4_sub -all
```
Every command completed with catch code 0 (no errors). A miss returned the empty string. Main table and subtable gave the same result on every row.

### Key roles
- T: plain `table lookup` at 3, 7, 11, 14 s. T2: plain `table lookup` once at 3 s. N: `table lookup -notouch` at 3 and 7 s. O: never read except observation. R: only `timeout/lifetime` reads.

### Trace (run 1; run 2 identical values, different TMMs)
| t (s) | TMM | request | result (main; subtable identical) |
| --- | --- | --- | --- |
| 0.00 | 0 | set | `table set` returned the value (`v_T`, …), rc 0 |
| 0.52 | 1 | remaining R | timeout-rem 5, lifetime-rem 14, `table timeout` 6, `table lifetime` 15 |
| 3.02 | 2 | lookup T,T2 | `v_T`, `v_T2` |
| 3.04 | 1 | lookup -notouch N | `v_N` |
| 3.05 | 0 | obs | T,T2,N,O,R all present; subkeys `N O R T T2` |
| 5.01 | 3 | remaining R | timeout-rem **1**, lifetime-rem 10 (0.52 s read did not refresh idle) |
| 7.05 | 0 | lookup T | `v_T` |
| 7.07 | 0 | lookup -notouch N | **miss** (idle 6 s from insert; -notouch read at 3 s did not refresh) |
| 8.01 | 2 | obs | T `v_T`, T2 `v_T2` (refreshed at 3.02 → idle to ~9), N miss, O miss, R miss (the 0.5/5 s timeout/lifetime reads did not refresh); subkeys `T T2` |
| 11.01 | 2 | lookup T | `v_T` |
| 12.01 | 0 | obs | T present; T2 miss (idle expired ~9 s); subkeys `T` |
| 12.03 | 3 | remaining R | all six reads → rc 0, empty |
| 14.05 | 3 | lookup T | `v_T` |
| 14.56 | 0 | obs | T present |
| 16.52 | 1 | obs | **T miss** (lifetime 15 s reached despite touches at 3/7/11/14); subkeys empty |
| 20.03 | 1 | obs | all miss |
| 20.04 | 0 | delete | rc 0, empty |

- Values written on one TMM/connection were read on the other three TMMs and on later connections; no CPU-local scoping observed.
- `table timeout -remaining` / `table lifetime -remaining` are integer seconds and did not refresh the idle timer. Run 2 matched to the second (times within ±0.05 s).

Raw: raw/STATE-6-run1.txt, raw/STATE-6-run2.txt. Lab keys deleted at the end of each run (`/s6/del`), and observed absent.

## STATE-7 — RULE_INIT execution vs rule loading

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM, 4 TMMs (`tmsh show sys tmm-info`: 0.0, 0.1, 0.2, 0.3; `provision.tmmcount` 0 = auto). Rules loaded with `tmsh load sys config merge file` (rule per command, `bnc2_s7_<cmd>`), initially attached to nothing. Raw: raw/STATE-7.txt (full /var/log/ltm lines incl. tmm process). Repeat count 1 per command.

Rule: `when RULE_INIT { log local0. "FU2|S7|<cmd>|before"; set rc [catch {<CMD>} r]; log local0. "FU2|S7|<cmd>|after rc=$rc <$r> len=[string length $r]" }`

Phases per rule: (1) load unattached; (2) `tmsh modify ltm virtual bnc2_vs rules { rule }` (attach to virtual); (3) re-load (merge) the same rule with an appended `# touch` comment while attached. Markers counted in /var/log/ltm within 2 s after each step.

Status: all 7 measured. Load accepted for all (rc=0); load warnings for the HTTP commands only.

| cmd | exact load message (mcpd warning) | RULE_INIT before / after markers at load (unattached) | tmm processes | runtime result of CMD in RULE_INIT (rc, error text) | after attach | after re-load with comment |
|---|---|---|---|---|---|---|
| ctl | none | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=0 <1>` (len 1) | 0 markers | 0 markers |
| uri | `command is not valid in RULE_INIT (RULE_INIT)` | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Invalid context (line 1)     invoked from within "HTTP::uri">` (len 60) | 0 markers | 0 markers |
| status | `command is not valid in RULE_INIT (RULE_INIT)` | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Invalid context (line 1)     invoked from within "HTTP::status">` (len 63) | 0 markers | 0 markers |
| respond | `command is not valid in RULE_INIT (RULE_INIT)` | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Operation not supported (line 1)     invoked from within "HTTP::respond 200 content {lab}">` (len 90) | 0 markers | 0 markers |
| hcollect | `command is not valid in RULE_INIT (RULE_INIT)` | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Invalid context (line 1)     invoked from within "HTTP::collect 4">` (len 66) | 0 markers | 0 markers |
| tcollect | none | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Operation not supported (line 1)     invoked from within "TCP::collect 4">` (len 73) | 0 markers | 0 markers |
| tpayload | none | 4 / 4 | tmm,tmm1,tmm2,tmm3 | `rc=1 <Operation not supported (line 1)     invoked from within "TCP::payload">` (len 71) | 0 markers | 0 markers |

### Observations (facts)
- RULE_INIT executes at rule load into TMM even when the rule is attached to nothing: one `before` and one `after` per TMM (4 TMMs: tmm, tmm1, tmm2, tmm3 -> 4 runs). Attaching to a virtual and re-loading the rule with a comment-only change produced no further RULE_INIT markers within 2 s.
- Control (`set x 1; set x`): rc=0 result `1` on every TMM.
- `HTTP::uri`, `HTTP::status`, `HTTP::respond`, `HTTP::collect`: mcpd load WARNING `command is not valid in RULE_INIT (RULE_INIT)` (load still succeeds, rc=0); at run time the catch returns rc=1: `Invalid context (line 1)\n    invoked from within "HTTP::uri"` (same shape for status, collect), `HTTP::respond 200 content {lab}` -> `Operation not supported (line 1)\n    invoked from within "HTTP::respond 200 content {lab}"`.
- `TCP::collect 4` and `TCP::payload`: no load warning; run time rc=1 `Operation not supported (line 1) ... invoked from within "TCP::collect 4"` / `"TCP::payload"` on all 4 TMMs.
- Every RULE_INIT script ran to completion (before and after on each TMM); a caught command error did not abort initialization. No companion traffic control was run.

## STATE-8 — TCP collection, side and release (slot 3)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. TCP-only virtual `bnc3_tvs` 192.168.9.24:19933, profiles `tcp {}` (no HTTP), SNAT
automap, pool `bnc3_tpool` → dev 192.168.9.80:19973: python raw TCP marker server that logs each received byte group with a timestamp,
echoes `E<conn>:<bytes>`, or, on receiving `srv`, sends `ab`, sleeps 1500 ms, sends `cd`. Client: python raw socket on dev.
One rule `bnc3_tcp` (default priority) reloaded per variant. Run ~13:11–13:13 PST.

| Variant | Status |
| --- | --- |
| C1 client `TCP::collect 4` in CLIENT_ACCEPTED, read + `TCP::release` in CLIENT_DATA | measured (2 reps) |
| C0 no-collection control | measured (2 reps) |
| C2 collect 4, no release, client closes 300 ms after the data event | measured (2 reps) |
| C3 collect 4, only `ab` sent, client closes (extra bounded row) | measured (2 reps) |
| S1 server `TCP::collect 4` in SERVER_CONNECTED, read + release in SERVER_DATA | measured (2 reps) |
| S0 server no-collection control | measured (2 reps) |
| S2 server collect 4, no release | measured (2 reps) |

### Rule (generated; C1 shown, other rows drop/move the collect and release lines)

```tcl
when CLIENT_ACCEPTED {
    set cd_n 0
    set sd_n 0
    set c [catch {TCP::collect 4} res]
    log local0. "FU3|S8 CLIENT_ACCEPTED t=[clock clicks -milliseconds] cp=[TCP::client_port] collect=4 rc=$c res=<$res>"
}
when CLIENT_DATA {
    incr cd_n
    set c1 [catch {TCP::payload} r1]
    set c2 [catch {TCP::payload length} r2]
    set c3 [catch {clientside {TCP::payload}} r3]
    set c4 [catch {serverside {TCP::payload}} r4]
    log local0. "FU3|S8 CLIENT_DATA t=... cp=... gen=$cd_n payload=$c1<$r1> length=$c2<$r2> clientside_payload=$c3<$r3> serverside_payload=$c4<$r4>"
    set c [catch {TCP::release} res]
    log local0. "FU3|S8 CLIENT_DATA t=... gen=$cd_n release rc=$c res=<$res> length_after=[TCP::payload length]"
}
when SERVER_CONNECTED {
    log local0. "FU3|S8 SERVER_CONNECTED t=... cp=... no_collect sport=[TCP::local_port]"
    # S1/S2: set c [catch {TCP::collect 4} res] ; log
}
when SERVER_DATA {
    incr sd_n
    set c1 [catch {TCP::payload} r1]
    set c2 [catch {TCP::payload length} r2]
    set c3 [catch {serverside {TCP::payload}} r3]
    set c4 [catch {clientside {TCP::payload}} r4]
    log local0. "FU3|S8 SERVER_DATA t=... gen=$sd_n payload=$c1<$r1> length=$c2<$r2> serverside_payload=$c3<$r3> clientside_payload=$c4<$r4>"
    # S1: set c [catch {TCP::release} res] ; log
}
when SERVER_CLOSED { log local0. "FU3|S8 SERVER_CLOSED t=... cd_n=$cd_n sd_n=$sd_n" }
when CLIENT_CLOSED { log local0. "FU3|S8 CLIENT_CLOSED t=... cp=... cd_n=$cd_n sd_n=$sd_n" }
```

First attempt logged `[TCP::client_port]` in SERVER_CLOSED; it loaded but raised at runtime
`01220001:3: TCL error: /Common/bnc3_tcp <SERVER_CLOSED> - no clientside connection established (line 1)` on every close
(raw/STATE-8-first-attempt-SERVER_CLOSED-error.txt). Removed for the measured runs.

### Input

C rows: send `ab`, wait 1500 ms, send `cd` (C3: no `cd`), read, close (C1/C0 after 2000 ms; C2 after 300 ms; C3 at +1500 ms).
S rows: send `srv`; backend sends `ab`, 1500 ms, `cd`; client reads 3000 ms then closes.

### Results (ms relative to CLIENT_ACCEPTED clicks; both reps identical)

| Row | iRule trace | Backend marker log | Client |
| --- | --- | --- | --- |
| C1 | CLIENT_ACCEPTED `collect=4 rc=0 res=<>` → CLIENT_DATA gen1 +1504: `payload=0<abcd> length=0<4> clientside_payload=0<abcd> serverside_payload=1<command serverside error:server side connection does not exist. (line 1)>` → release `rc=0 res=<4> length_after=0` → SERVER_CONNECTED +1504 → CLIENT_CLOSED/SERVER_CLOSED `cd_n=1 sd_n=0` | ACCEPT and single RECV `b'abcd'` at the time the client sent `cd` | `E<n>:abcd` 1 ms after sending `cd` |
| C0 | CLIENT_ACCEPTED `no_collect` → SERVER_CONNECTED +0 → CLIENT_CLOSED `cd_n=0 sd_n=0`; CLIENT_DATA **absent**, SERVER_DATA absent | RECV `b'ab'` at +0, RECV `b'cd'` at +1505 | `E:ab` at +2 ms, `E:cd` at +1506 ms |
| C2 | CLIENT_ACCEPTED collect 4 → CLIENT_DATA gen1 +1504 `payload=0<abcd> length=0<4>` (same side reads as C1), no release → SERVER_CONNECTED +1505 → CLIENT_CLOSED +1807 `cd_n=1` | RECV `b'abcd'` at `cd` time (implicit release at end of handler) | `E:abcd` 1 ms after `cd`, then close |
| C3 | CLIENT_ACCEPTED collect 4 → CLIENT_DATA gen1 +1505 (at client FIN) `payload=0<ab> length=0<2> clientside_payload=0<ab> serverside_payload=1<…server side connection does not exist. (line 1)>` → CLIENT_CLOSED +1505 `cd_n=1 sd_n=0`; SERVER_CONNECTED and SERVER_CLOSED **absent** | no connection, nothing received | closed by client |
| S1 | CLIENT_ACCEPTED `no_collect` → SERVER_CONNECTED +0 `collect=4 rc=0 res=<>` → SERVER_DATA gen1 +1501: `payload=0<abcd> length=0<4> serverside_payload=0<abcd> clientside_payload=0<>` → release `rc=0 res=<4> length_after=0` → CLIENT_CLOSED/SERVER_CLOSED `cd_n=0 sd_n=1` | RECV `b'srv'`; SENT `ab` +0, `cd` +1500 | single RECV `b'abcd'` at +1502 ms |
| S0 | CLIENT_ACCEPTED → SERVER_CONNECTED +0..1 → closes `sd_n=0`; SERVER_DATA **absent** | same sends | RECV `b'ab'` at +2 ms, `b'cd'` at +1502 ms |
| S2 | as S1 but no release: SERVER_DATA gen1 +1501 `payload=0<abcd>` … ; closes `sd_n=1` | same sends | single RECV `b'abcd'` at +1502 ms (implicit release) |

Notes: client-side collection delays the server connection until the CLIENT_DATA handler returns (SERVER_CONNECTED +1504 vs +0 without
collection). In CLIENT_DATA, `serverside {TCP::payload}` throws because no server flow exists yet; in SERVER_DATA, `clientside {TCP::payload}`
returns an empty string with code 0. `TCP::release` returns the released byte count (`4`). One data event per side per run; no client timeouts;
no TCL errors in the measured runs. Repeat count 2. Raw: raw/STATE-8.txt, raw/STATE-8-dev-tcp-marker-slot3.log.

## GROUP-1 — data-group direction, ordering, exact lookups

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. Virtual bnc2_vs (192.168.9.24:19922) tcp+http, SNAT automap, pool -> echo backend dev:19962. Rule runs in HTTP_REQUEST on one `GET /g1 HTTP/1.1` (Connection: close). One run each, repeat count 1.

Status: internal string group A (`bnc2_dg_a`, measured), internal string group B (`bnc2_dg_b`, reverse insertion order, measured), external string group (`bnc2_dg_x` via `sys file data-group bnc2_extf`, measured).

Data (all groups same records; values: `/api/`=base, `/api/v2/`=specific, `/other/`=other, `/empty/`=(no value)):

- A: internal; records submitted /api/, /api/v2/, /other/, /empty/ (tmsh list shows them alphabetical). B: internal; submitted /empty/, /other/, /api/v2/, /api/. X: external file `/other/ := other,` `/api/v2/ := specific,` `/api/ := base,` `/empty/ := "",` (file line `/empty/ := ,` and `/x := ` without comma were rejected at create: `has an invalid format, line: 1`; `separator ,` rejected: `invalid separator ','`). Default separator `:=` and trailing `,` required.

Rule shape per probe: `set rc [catch {SCRIPT} v]; log local0. "FU2|G1|<label>|rc=$rc|<$v> len=[string length $v]"` (all rc=0 unless shown). Cell format `<value>`; `[0]` = empty string (len 0). Where A/B/X differ cell shows `A | B | X`.

### Enumeration (return value of `class names`, `class get`, `class type`, `class size`)

| probe | A | B | X |
|---|---|---|---|
| class type/size | <string 4> | <string 4> | <string 4> |
| class names | </api/ /api/v2/ /other/ /empty/> | </empty/ /other/ /api/v2/ /api/> | </other/ /empty/ /api/v2/ /api/> |
| class get | <{/api/ base} {/api/v2/ specific} {/other/ other} {/empty/ {}}> | <{/empty/ {}} {/other/ other} {/api/v2/ specific} {/api/ base}> | <{/other/ other} /empty/ {/api/v2/ specific} {/api/ base}> |

### Lookups (class match: item starts_with RECORD for starts_with; class search: RECORD starts_with item)

| probe | A | B | X |
|---|---|---|---|
| match equals /api/ | <1> | = | = |
| match -name equals /api/ | </api/> | = | = |
| match -value equals /api/ | <base> | = | = |
| match -all equals /api/ | <1> | = | = |
| search equals /api/ | <1> | = | = |
| search -name equals /api/ | </api/> | = | = |
| search -value equals /api/ | <base> | = | = |
| search -all equals /api/ | <1> | = | = |
| match starts_with /api/ | <1> | = | = |
| match -name starts_with /api/ | </api/> | = | = |
| match -value starts_with /api/ | <base> | = | = |
| match -all starts_with /api/ | <1> | = | = |
| search starts_with /api/ | <1> | = | = |
| search -name starts_with /api/ | </api/> | </api/v2/> | </api/v2/> |
| search -value starts_with /api/ | <base> | <specific> | <specific> |
| search -all starts_with /api/ | <2> | = | = |
| names+lsearch /api/ | <0> | <3> | <3> |
| match equals /api/v2/ | <1> | = | = |
| match -name equals /api/v2/ | </api/v2/> | = | = |
| match -value equals /api/v2/ | <specific> | = | = |
| match -all equals /api/v2/ | <1> | = | = |
| search equals /api/v2/ | <1> | = | = |
| search -name equals /api/v2/ | </api/v2/> | = | = |
| search -value equals /api/v2/ | <specific> | = | = |
| search -all equals /api/v2/ | <1> | = | = |
| match starts_with /api/v2/ | <1> | = | = |
| match -name starts_with /api/v2/ | </api/v2/> | = | = |
| match -value starts_with /api/v2/ | <specific> | = | = |
| match -all starts_with /api/v2/ | <2> | = | = |
| search starts_with /api/v2/ | <1> | = | = |
| search -name starts_with /api/v2/ | </api/v2/> | = | = |
| search -value starts_with /api/v2/ | <specific> | = | = |
| search -all starts_with /api/v2/ | <1> | = | = |
| names+lsearch /api/v2/ | <1> | <2> | <2> |
| match equals /api/v2/health | <0> | = | = |
| match -name equals /api/v2/health | <>[0] | = | = |
| match -value equals /api/v2/health | <>[0] | = | = |
| match -all equals /api/v2/health | <0> | = | = |
| search equals /api/v2/health | <0> | = | = |
| search -name equals /api/v2/health | <>[0] | = | = |
| search -value equals /api/v2/health | <>[0] | = | = |
| search -all equals /api/v2/health | <0> | = | = |
| match starts_with /api/v2/health | <1> | = | = |
| match -name starts_with /api/v2/health | </api/v2/> | = | = |
| match -value starts_with /api/v2/health | <specific> | = | = |
| match -all starts_with /api/v2/health | <2> | = | = |
| search starts_with /api/v2/health | <0> | = | = |
| search -name starts_with /api/v2/health | <>[0] | = | = |
| search -value starts_with /api/v2/health | <>[0] | = | = |
| search -all starts_with /api/v2/health | <0> | = | = |
| names+lsearch /api/v2/health | <-1> | = | = |
| match equals /api/v | <0> | = | = |
| match -name equals /api/v | <>[0] | = | = |
| match -value equals /api/v | <>[0] | = | = |
| match -all equals /api/v | <0> | = | = |
| search equals /api/v | <0> | = | = |
| search -name equals /api/v | <>[0] | = | = |
| search -value equals /api/v | <>[0] | = | = |
| search -all equals /api/v | <0> | = | = |
| match starts_with /api/v | <1> | = | = |
| match -name starts_with /api/v | </api/> | = | = |
| match -value starts_with /api/v | <base> | = | = |
| match -all starts_with /api/v | <1> | = | = |
| search starts_with /api/v | <1> | = | = |
| search -name starts_with /api/v | </api/v2/> | = | = |
| search -value starts_with /api/v | <specific> | = | = |
| search -all starts_with /api/v | <1> | = | = |
| names+lsearch /api/v | <-1> | = | = |
| match equals /API/v2/ | <0> | = | = |
| match -name equals /API/v2/ | <>[0] | = | = |
| match -value equals /API/v2/ | <>[0] | = | = |
| match -all equals /API/v2/ | <0> | = | = |
| search equals /API/v2/ | <0> | = | = |
| search -name equals /API/v2/ | <>[0] | = | = |
| search -value equals /API/v2/ | <>[0] | = | = |
| search -all equals /API/v2/ | <0> | = | = |
| match starts_with /API/v2/ | <0> | = | = |
| match -name starts_with /API/v2/ | <>[0] | = | = |
| match -value starts_with /API/v2/ | <>[0] | = | = |
| match -all starts_with /API/v2/ | <0> | = | = |
| search starts_with /API/v2/ | <0> | = | = |
| search -name starts_with /API/v2/ | <>[0] | = | = |
| search -value starts_with /API/v2/ | <>[0] | = | = |
| search -all starts_with /API/v2/ | <0> | = | = |
| names+lsearch /API/v2/ | <-1> | = | = |
| match equals /miss | <0> | = | = |
| match -name equals /miss | <>[0] | = | = |
| match -value equals /miss | <>[0] | = | = |
| match -all equals /miss | <0> | = | = |
| search equals /miss | <0> | = | = |
| search -name equals /miss | <>[0] | = | = |
| search -value equals /miss | <>[0] | = | = |
| search -all equals /miss | <0> | = | = |
| match starts_with /miss | <0> | = | = |
| match -name starts_with /miss | <>[0] | = | = |
| match -value starts_with /miss | <>[0] | = | = |
| match -all starts_with /miss | <0> | = | = |
| search starts_with /miss | <0> | = | = |
| search -name starts_with /miss | <>[0] | = | = |
| search -value starts_with /miss | <>[0] | = | = |
| search -all starts_with /miss | <0> | = | = |
| names+lsearch /miss | <-1> | = | = |
| match equals /empty/ | <1> | = | = |
| match -name equals /empty/ | </empty/> | = | = |
| match -value equals /empty/ | <>[0] | = | = |
| match -all equals /empty/ | <1> | = | = |
| search equals /empty/ | <1> | = | = |
| search -name equals /empty/ | </empty/> | = | = |
| search -value equals /empty/ | <>[0] | = | = |
| search -all equals /empty/ | <1> | = | = |
| match starts_with /empty/ | <1> | = | = |
| match -name starts_with /empty/ | </empty/> | = | = |
| match -value starts_with /empty/ | <>[0] | = | = |
| match -all starts_with /empty/ | <1> | = | = |
| search starts_with /empty/ | <1> | = | = |
| search -name starts_with /empty/ | </empty/> | = | = |
| search -value starts_with /empty/ | <>[0] | = | = |
| search -all starts_with /empty/ | <1> | = | = |
| names+lsearch /empty/ | <3> | <0> | <1> |
| match equals /other/x | <0> | = | = |
| match -name equals /other/x | <>[0] | = | = |
| match -value equals /other/x | <>[0] | = | = |
| match -all equals /other/x | <0> | = | = |
| search equals /other/x | <0> | = | = |
| search -name equals /other/x | <>[0] | = | = |
| search -value equals /other/x | <>[0] | = | = |
| search -all equals /other/x | <0> | = | = |
| match starts_with /other/x | <1> | = | = |
| match -name starts_with /other/x | </other/> | = | = |
| match -value starts_with /other/x | <other> | = | = |
| match -all starts_with /other/x | <1> | = | = |
| search starts_with /other/x | <0> | = | = |
| search -name starts_with /other/x | <>[0] | = | = |
| search -value starts_with /other/x | <>[0] | = | = |
| search -all starts_with /other/x | <0> | = | = |
| names+lsearch /other/x | <-1> | = | = |

### Interpretation
- `class match X starts_with dg`: true when X begins with a record name; `-name` for `/api/v2/health` returns `/api/v2/` (the longest) in A, B and X, independent of record order/insertion/external. `-all` returned a count (`2` when two records are prefixes, `1`/`0` otherwise), not a list. `class match` default (no option) returns 0/1.
- `class search dg starts_with X`: reversed direction (a record begins with the item). Item `/api/v` hits only `/api/v2/`; item `/api/` hits both `/api/` and `/api/v2/` and the reported name is order dependent: `/api/` in A, `/api/v2/` in B and X (first in enumeration order). `search -all starts_with /api/` returned `2` (a count). `/api/v2/health` as item misses (no record begins with it).
- `class match equals` is exact, case-sensitive (`/API/v2/` miss). Empty-value record `/empty/`: boolean 1, `-name` `/empty/`, `-value` empty string (len 0): empty value is indistinguishable from miss on `-value`; distinguish with the boolean or `-name`. External `""` value also yields empty (len 0).
- `class names` enumeration order differs per group (A insertion order, B its (reverse) insertion order, X neither file order nor alphabetical: `/other/ /empty/ /api/v2/ /api/`); `lsearch -exact [class names dg] item` index follows that order; exact hit `lsearch>=0` agrees with `class match equals` boolean on every subject; miss is `-1`.

## PERF-2 — Repeated transformations and data-group lookup timing (slot 4)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM. 4 TMM threads.

| Variant | Status |
| --- | --- |
| Correctness check (URI::decode output; class match vs class names+lsearch, hit and miss; both groups) | measured |
| Timing: URI::decode ×1, ×2, ×1 consumed twice | measured (2 runs) |
| Timing: `class match … equals` vs `class names` + `lsearch -exact`, small group (3 records) and 200-record group | measured (2 runs) |

### Fixtures
- `bnc4_dg` (internal string): `"/api/" { data base }`, `"/api/v2/" { data specific }`, `"/other/" { data other }`. This is the GROUP-1 record set.
- `bnc4_dg2` (internal string): 200 records `"/p000/" { data v0 }` … `"/p199/" { data v199 }`. The test key is `/p100/`.
- Decode input (braced literal): `/a%20b%2Fc%3Fd%25e` (18 chars).

### Variants (rule-level `timing on`, `when HTTP_REQUEST { … }`)
| name | body |
| --- | --- |
| p1_base | *(empty)*; this is the same baseline as PERF-1 |
| p2_d1 | `set r [URI::decode {/a%20b%2Fc%3Fd%25e}]; set a [string length $r]` |
| p2_d2 | `set r1 [URI::decode {…}]; set r2 [URI::decode {…}]; set a [string length $r1]; set b [string length $r2]` |
| p2_d1x2 | `set r [URI::decode {…}]; set a [string length $r]; set b [string length $r]` |
| p2_cm | `set r [class match -- "/api/v2/" equals bnc4_dg]` |
| p2_cn | `set r [expr {[lsearch -exact [class names bnc4_dg] "/api/v2/"] >= 0}]` |
| p2_cm2 | `set r [class match -- "/p100/" equals bnc4_dg2]` |
| p2_cn2 | `set r [expr {[lsearch -exact [class names bnc4_dg2] "/p100/"] >= 0}]` |

### Correctness check (rule bnc4_p_trace; `catch` code then result)
- `URI::decode {/a%20b%2Fc%3Fd%25e}` → 0 `/a b/c?d%e` (length 10)
- `class match -- "/api/v2/" equals bnc4_dg` → 0 `1`; `lsearch -exact [class names bnc4_dg] "/api/v2/" >= 0` → 0 `1`
- miss key `/api/v`: class match → 0 `0`; lsearch → 0 `0`
- `/p100/` on bnc4_dg2: class match → 0 `1`; lsearch → 0 `1`
- `class names bnc4_dg` → `/api/ /api/v2/ /other/`; `llength [class names bnc4_dg2]` → 200

### Measurement method (PERF-1 and PERF-2)
- Virtual `bnc4_vs` 192.168.9.24:19924, `tcp http`, no pool. Rules: the measured rule (priority 500, rule-level `timing on`, one `when HTTP_REQUEST { BODY }`), then `bnc4_p_resp` (`when HTTP_REQUEST priority 900 { HTTP::respond 200 content ok X-TMM [TMM::cmp_unit] }`, no timing). The measured rule is swapped with `tmsh modify ltm virtual bnc4_vs rules { … }`. All rules were loaded once before the series, so "first" is the rule's first execution after load.
- Client (dev): python `http.client`, **one keep-alive TCP connection per batch**, GET `/api/health` (or `/other` for miss), 20 ms sleep between requests. One connection, so one TMM per batch (TMM taken from `X-TMM`).
- Per batch: `tmsh reset-stats ltm rule <rule>`, wait 2.5 s, traffic, wait 3.5 s, then read `tmsh show ltm rule <rule> raw`. Counters update about 1–2 s late; a read straight after traffic still showed the previous values.
- Batch sequence for each variant: `first` (1 request), `warm1..3` (16 requests each), and for PERF-1 also `miss` (16 × `/other`). The baseline `p1_base` (empty handler) alternates between variants.
- Units: CPU cycles (`CPU Cycles on Executing`, Average/Maximum/Minimum), event `HTTP_REQUEST`. Host CPU is an Intel Core Ultra 7 265K, and the VE reports `cpu MHz 3878.4` with 4 vCPU.
- **Counter scope:** the counters are aggregated over 4 TMMs. Only aggregated values are exposed: `tmsh show ltm rule`, REST `/stats` and `tmctl rule_stat` give identical aggregated rows, and no per-TMM row exists. `total-executions` is the sum across TMMs. `Minimum` was 0 in every read, including single-execution reads where avg = max, so it is not usable. An aggregation probe ran 3 × 8 requests on separate connections without a reset. When later batches ran on other TMMs, `Average` stayed at the first TMM's value, and it changed only once (8071 → 25051) when tmm3 joined. This matches Average = max of the per-TMM averages, but the probe does not prove it. Each batch here runs on one TMM after a reset, so its `Average` is that batch's mean per execution. Total cycles were not exposed. avg × executions is only an estimate.
- Concurrency: before each batch, `tmsh -q list ltm virtual one-line | grep -c 'bnc[123]_'` was recorded per row. run1 is the first pass. In run1, 2 rows had 2 and 13 rows had 1. In run2, every one of the 104 rows was 0, so other slots' virtuals were absent. TMM had restarted at 13:07:40–13:09:18 appliance time, before either run. That restart is unrelated to these rules; see the report.
- Noise: the spread between warm batches of the same variant is large, up to 3–7×, for example `p1_ri` 91675 / 17482 / 32662. Most variant differences are smaller than that spread. Medians are shown, but the raw rows are authoritative.

### Results

#### run1 (21:21:17–21:26:42 client clock UTC; other slots' bnc1-3 virtuals present at batch start: values [0], counts 0:44)

| # | variant | batch | path | TMM | exec | avg | max | min | fail |
|---|---|---|---|---|---|---|---|---|---|
| 1 | p1_base | first | /api/health | ['1'] | 1 | 9470 | 9470 | 0 | 0 |
| 2 | p1_base | warm1 | /api/health | ['3'] | 16 | 3191 | 9888 | 0 | 0 |
| 3 | p1_base | warm2 | /api/health | ['3'] | 16 | 2724 | 10124 | 0 | 0 |
| 4 | p1_base | warm3 | /api/health | ['1'] | 16 | 4622 | 9515 | 0 | 0 |
| 5 | p2_d1 | first | /api/health | ['2'] | 1 | 53159 | 53159 | 0 | 0 |
| 6 | p2_d1 | warm1 | /api/health | ['1'] | 16 | 17325 | 72055 | 0 | 0 |
| 7 | p2_d1 | warm2 | /api/health | ['1'] | 16 | 4249 | 42408 | 0 | 0 |
| 8 | p2_d1 | warm3 | /api/health | ['0'] | 16 | 33070 | 56360 | 0 | 0 |
| 9 | p2_d2 | first | /api/health | ['1'] | 1 | 46787 | 46787 | 0 | 0 |
| 10 | p2_d2 | warm1 | /api/health | ['1'] | 16 | 10841 | 53540 | 0 | 0 |
| 11 | p2_d2 | warm2 | /api/health | ['1'] | 16 | 19128 | 47950 | 0 | 0 |
| 12 | p2_d2 | warm3 | /api/health | ['0'] | 16 | 10322 | 48597 | 0 | 0 |
| 13 | p2_d1x2 | first | /api/health | ['1'] | 1 | 53524 | 53524 | 0 | 0 |
| 14 | p2_d1x2 | warm1 | /api/health | ['0'] | 16 | 17269 | 43741 | 0 | 0 |
| 15 | p2_d1x2 | warm2 | /api/health | ['2'] | 16 | 11908 | 55138 | 0 | 0 |
| 16 | p2_d1x2 | warm3 | /api/health | ['0'] | 16 | 11148 | 42895 | 0 | 0 |
| 17 | p1_base | first | /api/health | ['0'] | 1 | 8995 | 8995 | 0 | 0 |
| 18 | p1_base | warm1 | /api/health | ['0'] | 16 | 1846 | 8100 | 0 | 0 |
| 19 | p1_base | warm2 | /api/health | ['2'] | 16 | 2717 | 8014 | 0 | 0 |
| 20 | p1_base | warm3 | /api/health | ['0'] | 16 | 1201 | 8856 | 0 | 0 |
| 21 | p2_cm | first | /api/health | ['3'] | 1 | 71141 | 71141 | 0 | 0 |
| 22 | p2_cm | warm1 | /api/health | ['0'] | 16 | 10830 | 83999 | 0 | 0 |
| 23 | p2_cm | warm2 | /api/health | ['0'] | 16 | 30361 | 57252 | 0 | 0 |
| 24 | p2_cm | warm3 | /api/health | ['0'] | 16 | 30077 | 63610 | 0 | 0 |
| 25 | p2_cn | first | /api/health | ['3'] | 1 | 62028 | 62028 | 0 | 0 |
| 26 | p2_cn | warm1 | /api/health | ['3'] | 16 | 10822 | 54047 | 0 | 0 |
| 27 | p2_cn | warm2 | /api/health | ['0'] | 16 | 14303 | 63275 | 0 | 0 |
| 28 | p2_cn | warm3 | /api/health | ['2'] | 16 | 7937 | 66044 | 0 | 0 |
| 29 | p1_base | first | /api/health | ['2'] | 1 | 10276 | 10276 | 0 | 0 |
| 30 | p1_base | warm1 | /api/health | ['1'] | 16 | 4369 | 8922 | 0 | 0 |
| 31 | p1_base | warm2 | /api/health | ['2'] | 16 | 4242 | 11534 | 0 | 0 |
| 32 | p1_base | warm3 | /api/health | ['3'] | 16 | 4681 | 12100 | 0 | 0 |
| 33 | p2_cm2 | first | /api/health | ['3'] | 1 | 71132 | 71132 | 0 | 0 |
| 34 | p2_cm2 | warm1 | /api/health | ['2'] | 16 | 12597 | 88238 | 0 | 0 |
| 35 | p2_cm2 | warm2 | /api/health | ['2'] | 16 | 14970 | 79155 | 0 | 0 |
| 36 | p2_cm2 | warm3 | /api/health | ['2'] | 16 | 19128 | 78869 | 0 | 0 |
| 37 | p2_cn2 | first | /api/health | ['0'] | 1 | 72960 | 72960 | 0 | 0 |
| 38 | p2_cn2 | warm1 | /api/health | ['1'] | 16 | 17515 | 94827 | 0 | 0 |
| 39 | p2_cn2 | warm2 | /api/health | ['0'] | 16 | 17737 | 65577 | 0 | 0 |
| 40 | p2_cn2 | warm3 | /api/health | ['0'] | 16 | 23719 | 83804 | 0 | 0 |
| 41 | p1_base | first | /api/health | ['2'] | 1 | 10271 | 10271 | 0 | 0 |
| 42 | p1_base | warm1 | /api/health | ['1'] | 16 | 3577 | 12225 | 0 | 0 |
| 43 | p1_base | warm2 | /api/health | ['0'] | 16 | 2005 | 8195 | 0 | 0 |
| 44 | p1_base | warm3 | /api/health | ['2'] | 16 | 10182 | 14266 | 0 | 0 |

| variant | first-invocation cycles | warm batch avgs (16 each) | median warm | miss avg (/other) |
|---|---|---|---|---|
| p1_base | 9470, 8995, 10276, 10271 | 3191, 2724, 4622, 1846, 2717, 1201, 4369, 4242, 4681, 3577, 2005, 10182 | 3384 | - |
| p2_d1 | 53159 | 17325, 4249, 33070 | 17325 | - |
| p2_d2 | 46787 | 10841, 19128, 10322 | 10841 | - |
| p2_d1x2 | 53524 | 17269, 11908, 11148 | 11908 | - |
| p2_cm | 71141 | 10830, 30361, 30077 | 30077 | - |
| p2_cn | 62028 | 10822, 14303, 7937 | 10822 | - |
| p2_cm2 | 71132 | 12597, 14970, 19128 | 14970 | - |
| p2_cn2 | 72960 | 17515, 17737, 23719 | 17737 | - |

#### run2 (21:34:40–21:40:05 client clock UTC; other slots' bnc1-3 virtuals present at batch start: values [0], counts 0:44)

| # | variant | batch | path | TMM | exec | avg | max | min | fail |
|---|---|---|---|---|---|---|---|---|---|
| 1 | p1_base | first | /api/health | ['0'] | 1 | 9476 | 9476 | 0 | 0 |
| 2 | p1_base | warm1 | /api/health | ['2'] | 16 | 3671 | 12617 | 0 | 0 |
| 3 | p1_base | warm2 | /api/health | ['2'] | 16 | 4120 | 10465 | 0 | 0 |
| 4 | p1_base | warm3 | /api/health | ['3'] | 16 | 3436 | 10367 | 0 | 0 |
| 5 | p2_d1 | first | /api/health | ['2'] | 1 | 43250 | 43250 | 0 | 0 |
| 6 | p2_d1 | warm1 | /api/health | ['2'] | 16 | 19026 | 59134 | 0 | 0 |
| 7 | p2_d1 | warm2 | /api/health | ['3'] | 16 | 6358 | 43384 | 0 | 0 |
| 8 | p2_d1 | warm3 | /api/health | ['3'] | 16 | 11485 | 52311 | 0 | 0 |
| 9 | p2_d2 | first | /api/health | ['3'] | 1 | 47488 | 47488 | 0 | 0 |
| 10 | p2_d2 | warm1 | /api/health | ['1'] | 16 | 15314 | 78497 | 0 | 0 |
| 11 | p2_d2 | warm2 | /api/health | ['0'] | 16 | 11787 | 55336 | 0 | 0 |
| 12 | p2_d2 | warm3 | /api/health | ['1'] | 16 | 29022 | 81180 | 0 | 0 |
| 13 | p2_d1x2 | first | /api/health | ['0'] | 1 | 48436 | 48436 | 0 | 0 |
| 14 | p2_d1x2 | warm1 | /api/health | ['2'] | 16 | 7468 | 46841 | 0 | 0 |
| 15 | p2_d1x2 | warm2 | /api/health | ['1'] | 16 | 8748 | 51163 | 0 | 0 |
| 16 | p2_d1x2 | warm3 | /api/health | ['3'] | 16 | 14410 | 50965 | 0 | 0 |
| 17 | p1_base | first | /api/health | ['1'] | 1 | 8823 | 8823 | 0 | 0 |
| 18 | p1_base | warm1 | /api/health | ['2'] | 16 | 3494 | 16438 | 0 | 0 |
| 19 | p1_base | warm2 | /api/health | ['3'] | 16 | 2509 | 10316 | 0 | 0 |
| 20 | p1_base | warm3 | /api/health | ['0'] | 16 | 1580 | 9478 | 0 | 0 |
| 21 | p2_cm | first | /api/health | ['0'] | 1 | 59043 | 59043 | 0 | 0 |
| 22 | p2_cm | warm1 | /api/health | ['0'] | 16 | 29911 | 58326 | 0 | 0 |
| 23 | p2_cm | warm2 | /api/health | ['2'] | 16 | 6259 | 68543 | 0 | 0 |
| 24 | p2_cm | warm3 | /api/health | ['1'] | 16 | 10577 | 85913 | 0 | 0 |
| 25 | p2_cn | first | /api/health | ['3'] | 1 | 57255 | 57255 | 0 | 0 |
| 26 | p2_cn | warm1 | /api/health | ['2'] | 16 | 13310 | 57300 | 0 | 0 |
| 27 | p2_cn | warm2 | /api/health | ['0'] | 16 | 16586 | 76090 | 0 | 0 |
| 28 | p2_cn | warm3 | /api/health | ['1'] | 16 | 17746 | 65141 | 0 | 0 |
| 29 | p1_base | first | /api/health | ['2'] | 1 | 7838 | 7838 | 0 | 0 |
| 30 | p1_base | warm1 | /api/health | ['1'] | 16 | 5368 | 18659 | 0 | 0 |
| 31 | p1_base | warm2 | /api/health | ['0'] | 16 | 3384 | 13809 | 0 | 0 |
| 32 | p1_base | warm3 | /api/health | ['1'] | 16 | 2022 | 8832 | 0 | 0 |
| 33 | p2_cm2 | first | /api/health | ['3'] | 1 | 71218 | 71218 | 0 | 0 |
| 34 | p2_cm2 | warm1 | /api/health | ['2'] | 16 | 38342 | 98737 | 0 | 0 |
| 35 | p2_cm2 | warm2 | /api/health | ['0'] | 16 | 9805 | 57956 | 0 | 0 |
| 36 | p2_cm2 | warm3 | /api/health | ['0'] | 16 | 23208 | 86718 | 0 | 0 |
| 37 | p2_cn2 | first | /api/health | ['3'] | 1 | 68752 | 68752 | 0 | 0 |
| 38 | p2_cn2 | warm1 | /api/health | ['0'] | 16 | 20306 | 96899 | 0 | 0 |
| 39 | p2_cn2 | warm2 | /api/health | ['0'] | 16 | 37330 | 77580 | 0 | 0 |
| 40 | p2_cn2 | warm3 | /api/health | ['0'] | 16 | 26335 | 64559 | 0 | 0 |
| 41 | p1_base | first | /api/health | ['0'] | 1 | 8225 | 8225 | 0 | 0 |
| 42 | p1_base | warm1 | /api/health | ['1'] | 16 | 1053 | 8771 | 0 | 0 |
| 43 | p1_base | warm2 | /api/health | ['2'] | 16 | 2904 | 13221 | 0 | 0 |
| 44 | p1_base | warm3 | /api/health | ['0'] | 16 | 5400 | 15807 | 0 | 0 |

| variant | first-invocation cycles | warm batch avgs (16 each) | median warm | miss avg (/other) |
|---|---|---|---|---|
| p1_base | 9476, 8823, 7838, 8225 | 3671, 4120, 3436, 3494, 2509, 1580, 5368, 3384, 2022, 1053, 2904, 5400 | 3410 | - |
| p2_d1 | 43250 | 19026, 6358, 11485 | 11485 | - |
| p2_d2 | 47488 | 15314, 11787, 29022 | 15314 | - |
| p2_d1x2 | 48436 | 7468, 8748, 14410 | 8748 | - |
| p2_cm | 59043 | 29911, 6259, 10577 | 10577 | - |
| p2_cn | 57255 | 13310, 16586, 17746 | 16586 | - |
| p2_cm2 | 71218 | 38342, 9805, 23208 | 23208 | - |
| p2_cn2 | 68752 | 20306, 37330, 26335 | 26335 | - |

Interpretation: on this VE the batch-to-batch spread of 3–5× is larger than the differences between d1, d2 and d1x2, and between class match and class names+lsearch on 3 records. With 200 records, class names+lsearch had a higher median than class match in both runs (26335 vs 23208, and 17737 vs 14970), but the batches overlap.

## SCOPE-1 second build / GTM vocabulary

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM only.

### Second build
unavailable: only one build in the lab (21.1.0.1 0.0.26). The nearest accepted/rejected ASCII cases, LOAD-2 first group and one RE-1 equality case on this build are in LOAD-1.md (n=65521 accepted, 65522 rejected), LOAD-2.md and RE-1.md (RE1d `^abc$` vs `equals {abc}`). HTTP-1 absent/empty query pair: not run in this slot (HTTP-1 is another slot's case).

### GTM
GTM not provisioned (`tmsh show sys provision`: gtm 0 MB; `sys provision gtm { }`). Do not provision.
* `tmsh list gtm rule` / `tmsh list gtm listener` -> `Syntax Error: "gtm" unexpected argument`.
* `tmsh create gtm rule bnc1_g1 { when DNS_REQUEST { set a 1 } }` -> `Syntax Error: "gtm" unexpected argument`, rc=1.
* `tmsh load sys config merge file` containing `gtm rule /Common/bnc1_g2 { when DNS_REQUEST { set a 1 } }` -> rc=0, output only `Loading configuration...` (no warning), but nothing is created: `GET /mgmt/tm/gtm/rule` -> 404 `Public URI path not registered: /tm/gtm/rule`; the name is absent from bigip.conf/bigip_gtm.conf; syntactically broken gtm rule body gives `Syntax Error:(file at line: 2) incomplete command` and an unknown `gtm bogusobject` gives `"bogusobject" unexpected argument` (rc=1). So loader result: silent accept/no-op for well-formed `gtm rule`; evaluation unavailable.
* GTM math/regexp evaluation: unavailable (no GTM listener/provisioning). 

### Bonus: LTM-DNS DNS_REQUEST (not GTM)
A normal LTM rule with `when DNS_REQUEST` loads (rc=0) and attaches to a UDP virtual with `udp {}` + `dns {}` profiles (`ltm profile dns dns` has `enable-gtm yes`; no gtm module). Virtual bnc1_dvs 192.168.9.24:19921 udp, one DNS query (A www.example.test, id 0x1234) from dev; DNS reply returned (header `123481050001000000000000`). Event DNS_REQUEST evaluated (rule loaded with only a "use curly braces" warning for my `expr $e`), values from raw log:
| expr | code | value |
|---|---|---|
| `abs(-2)` | 0 | 2 |
| `sin(0.0)` | 1 | `unknown math function "sin"` |
| `abs()` | 1 | `too few arguments for math function` |
| `2 + 3` | 0 | 5 |
| `"abcd" matches "ab*"` | 0 | 1 |
| `"abcd" equals "abcd"` | 0 | 1 |
| `"abcd" matches_regex "^ab"` | 0 | 1 |
| `regexp {^ab} abcd` | 0 | 1 |
Identical to CLIENT_ACCEPTED results. Profile stack: udp + dns (LTM), rule priority n/a, event DNS_REQUEST. Repeat 1.

## SCOPE-1 addendum — GTM vocabulary on a real GTM listener (slot 1)

Platform: BIG-IP VE 21.1.0.1 build 0.0.26, LTM + GTM (gtm provisioned `nominal` by the coordinator; `tmsh show sys provision`: gtm 1 CPU, 844 MB). Runs 13:53 and 13:55 PST, 2026-12-07.

| Variant | Status |
| --- | --- |
| `gtm rule` load, 12 expressions + 9 `if` forms + 3 qname getters, `DNS_REQUEST` | measured (all 24 loaded rc=0), 2 runs |
| same, `LB_SELECTED` | measured (all 24 loaded rc=0), 2 runs |
| runtime of all above, rules attached to the wide IP, 2 queries per run | measured |
| benign `regexp {^api\.} $qname` / `matches_regex` in `DNS_REQUEST` and `LB_SELECTED` | measured (run 2, 2 qnames) |
| Earlier SCOPE-1 "silent accept/no-op" `gtm rule bnc1_g2` (merged while GTM was unprovisioned) | now present (see note) |

### Setup (exact)
```
gtm datacenter /Common/bnc1_dc { }
gtm server /Common/bnc1_gs { datacenter /Common/bnc1_dc addresses { 10.99.1.1 { device-name bnc1_gs } } product generic-host monitor none
    virtual-servers { bnc1_gvs { destination 10.99.1.10:80 } } }
gtm pool a /Common/bnc1_gpool { members { /Common/bnc1_gs:bnc1_gvs { member-order 0 } } monitor none }
gtm wideip a /Common/bnc1.example.test { aliases { api.bnc1.example.test } pools { /Common/bnc1_gpool { order 0 } } rules { <all bnc1_g* rules> } }
ltm virtual /Common/bnc1_gdns { destination 192.168.9.24:19931 ip-protocol udp mask 255.255.255.255 profiles { /Common/dns { } /Common/udp_gtm_dns { } } }
```
Listener = LTM virtual (no LTM rule) with stock `dns` profile (`enable-gtm yes`) + `udp_gtm_dns`, UDP 192.168.9.24:19931 (non-default port worked). Alias only in run 2. One `gtm rule` per expression, each merged separately with `tmsh load sys config merge file`, then all attached to the wide IP in one merge (48 rules run 1, 52 run 2; wide-IP rule order = load order: DN* then LB*).
Client: `dig +time=2 +tries=1 @192.168.9.24 -p 19931 bnc1.example.test A` from dev (and `api.bnc1.example.test` in run 2). Every answer: `status: NOERROR`, flags `qr aa rd ad`, `bnc1.example.test. 30 IN A 10.99.1.10` (baseline without rules identical).

Rule templates (gtm rule, tag `FU1|G|`):
```tcl
when DNS_REQUEST { set c [catch {set result [expr {EXPR}]} r]; log local0. "FU1|G|<id>|DNS_REQUEST|c=$c|len=[string length $r]|r=<$r>" }
when DNS_REQUEST { set c [catch {if {COND} {set r yes} else {set r no}} r]; log local0. "FU1|G|<id>|DNS_REQUEST|c=$c|r=<$r>" }
when DNS_REQUEST { set qname [DNS::question name]; set c [catch {regexp {^api\.} $qname} r]; set c2 [catch {regexp {^bnc1\.} $qname} r2]; log local0. "...qname=<$qname>|api:c=$c|r=<$r>|bnc1:c=$c2|r=<$r2>" }
when DNS_REQUEST { ...same with {expr {$qname matches_regex {^api\.}}} / {^bnc1\.} }
```
`LB_SELECTED` rows are the same bodies with `when LB_SELECTED` (regex rows use `[DNS::rrname]` there).

**Log location:** `log local0.` from gtm rules lands in **/var/log/ltm** (`info tmm2[22914]: Rule /Common/bnc1_gDNe0 <DNS_REQUEST>: FU1|G|...`); 0 lines in /var/log/gtm. Both events fired per query, `DNS_REQUEST` rules first, then `LB_SELECTED`, same TMM.

### Load
All 104 gtm-rule merges (52 per run) returned rc=0 with only `Loading configuration...`; every rule existed afterwards (`tmsh list gtm rule`). No warnings. Unknown function / arity / `set(1)` / `sin` are not load errors in gtm rules (same as LTM LOAD-2). `DNS::question name` in `LB_SELECTED` also loads (fails at runtime, below).

### Runtime — `set result [expr {EXPR}]` (identical in DNS_REQUEST and LB_SELECTED; 4 evaluations each: 2 runs × 2 queries)

| expr | load | code | value (len) | LTM LOAD-2 (CLIENT_ACCEPTED) |
|---|---|---|---|---|
| `2 + 3` | ok | 0 | `5` (1) | same |
| `abs(-2)` | ok | 0 | `2` (1) | same |
| `double(2)` | ok | 0 | `2.0` (3) | same |
| `int(2.75)` | ok | 0 | `2` (1) | same |
| `rand()` | ok | 0 | double: `0.835269209852` (14), `0.22415093343` (13), then `0.131537788143` (14) on every eval after `srand(1)` had run on that TMM | same type |
| `round(2.75)` | ok | 0 | `3` (1) | same |
| `srand(1)` | ok | 0 | `7.82636925943e-06` (17) | same |
| `wide(2)` | ok | 0 | `2` (1) | same |
| `sin(0.0)` | ok | 1 | `unknown math function "sin"` (27) | same |
| `abs()` | ok | 1 | `too few arguments for math function` (35) | same |
| `tcl_lsp_probe_missing(1)` | ok | 1 | `unknown math function "tcl_lsp_probe_missing"` (45) | same |
| `set(1)` | ok | 1 | `unknown math function "set"` (27) | same |

`if {COND}` forms (`2 + 3 == 5`, `abs(-2) == 2`, `double(2) == 2.0`, `int(2.75) == 2`, `rand() >= 0`, `round(2.75) == 3`, `srand(1) >= 0`, `wide(2) == 2`): code 0 `yes` in both events, all evals; `sin(0.0) == 0.0`: code 1 `unknown math function "sin"`.

### Runtime — qname getters

| getter | DNS_REQUEST | LB_SELECTED |
|---|---|---|
| `DNS::question name` | 0 `bnc1.example.test` / `api.bnc1.example.test` | **1** `DNS commmand not allowed outside DNS events. (line 1)     invoked from within "DNS::question name"` (sic, `commmand`) |
| `DNS::rrname` | 0 `bnc1.example.test` / `api.bnc1.example.test` | 0 same |
| `wideip name` | 0 `/Common/bnc1.example.test` (also for the alias query) | 0 same |

### Runtime — benign regex on qname (run 2; DNS_REQUEST via `DNS::question name`, LB_SELECTED via `DNS::rrname`)

| qname (len) | `regexp {^api\.} $qname` | `$qname matches_regex {^api\.}` | control `{^bnc1\.}` (both forms) |
|---|---|---|---|
| `bnc1.example.test` (17) | 0 / `0` | 0 / `0` | 0 / `1` |
| `api.bnc1.example.test` (21) | 0 / `1` | 0 / `1` | 0 / `0` |
Same in both events. No `TCL error` lines.

Interpretation: GTM-rule Tcl has the same math-function set, error texts and load-time leniency as LTM rules on this build; `rand()` state is per TMM and shared across rules/events after `srand(1)`.

### Note — earlier SCOPE-1 "silent no-op" rule
The `gtm rule /Common/bnc1_g2 { when DNS_REQUEST { set a 1 } }` merged in the original SCOPE-1 run while GTM was unprovisioned (then reported absent via REST/tmsh) was found **present** after provisioning: `tmsh list gtm rule /Common/bnc1_g2` showed it and `/config/bigip_gtm.conf` line 4 contained it. So the earlier merge was accepted and retained, just not visible until GTM was provisioned. Deleted from running config with `tmsh delete gtm rule /Common/bnc1_g2` (no save run by me). At final cleanup `grep -c bnc1 /config/bigip_gtm.conf` = 0: GTM config writes bigip_gtm.conf on its own after changes, which is how the original merge was retained.

Raw: raw/SCOPE-1-GTM.txt (run 1, then `=== RUN 2`). Scripts: slot1/g1.py. Repeat count: 2 runs × 2 queries.

---

## 2026-12-08 follow-up comparisons

These sections close the open comparisons that the runbook lists after the 2026-12-07 run. Their evidence records are
in [2026-12-08 comparisons](#2026-12-08-comparisons). The platform is the same appliance and build as the 2026-12-07
run: BIG-IP VE 21.1.0.1 build 0.0.26, LTM, APM and ASM provisioned (GTM not provisioned), 4 TMM threads. Times in
transcripts are client-host UTC unless they are TMM `clock clicks -milliseconds` values. The appliance's syslog
timestamps are PST.

| Comparison | Status |
| --- | --- |
| LOAD-2 arithmetic completion | measured (`RULE_INIT` ×4 TMMs, `CLIENT_ACCEPTED` ×2 connections) |
| RE-3 equality tier | measured (54 expressions, `RULE_INIT` ×4 TMMs, `CLIENT_ACCEPTED` ×2 connections) |
| STATE-3 distinct HTTP/2 stream IDs | measured (3 fresh connections per row) |
| STATE-4 selected-member field getters | measured (5 rows × 2 reps) |
| STATE-6 table count and touch behaviour | measured (2 reps); the combined `-notouch -count` form is rejected at load |
| STATE-8 attached TCP teardown | measured (3 rows × 2 reps) |
| PERF-3 VM instruction profiling | available on this build; measured (14 variants: first request plus 3 warm batches of 16) |

### LOAD-2 arithmetic completion (2026-12-08)

Each rule evaluates one braced literal expression in `RULE_INIT` and in `CLIENT_ACCEPTED`:

```tcl
set eb [catch {set ::errorCode} ec_before]
set code [catch {expr {EXPRESSION}} result]
set ea [catch {set ::errorCode} ec_after]
```

`RULE_INIT` ran once on each of the 4 TMMs when the rule was merged unattached. `CLIENT_ACCEPTED` ran on 2 TCP
connections after all nine rules were attached to the probe virtual. All 9 rules were accepted at load without a
warning. Every evaluation of a row gave the same result, in both events and on every TMM. `info patchlevel` was
`8.4.6` throughout.

| ID | `EXPRESSION` | Load | Catch code | Result |
| --- | --- | --- | --- | --- |
| m1 | `1 % 1.5` | accepted | 1 | `can't use floating-point value as operand of "%"` |
| m2 | `1.5 % 1` | accepted | 1 | `can't use floating-point value as operand of "%"` |
| m3 | `1 % 0.0` | accepted | 1 | `can't use floating-point value as operand of "%"` |
| c1 | `5 % 2` | accepted | 0 | `1` |
| c2 | `1 / 1.5` | accepted | 0 | `0.666666666667` |
| s1 | `0 && (1 % 1.5)` | accepted | 0 | `0` |
| s2 | `1 \|\| (1 % 1.5)` | accepted | 0 | `1` |
| r1 | `1 && (1 % 1.5)` | accepted | 1 | `can't use floating-point value as operand of "%"` |
| r2 | `0 \|\| (1 % 1.5)` | accepted | 1 | `can't use floating-point value as operand of "%"` |

`::errorCode` was `NONE` before and after every evaluation, with one exception: the first read on each TMM, in rule
m1's `RULE_INIT`, failed before the evaluation with `can't read "::errorCode": no such variable`, and the read after
the failing `expr` returned `NONE`. The remainder error carries no arithmetic error code. A short-circuited operand is
not evaluated; a reached one fails exactly as the direct expression does.

### RE-3 equality tier (2026-12-08)

The probe uses the same harness as LOAD-2 arithmetic, with `EXPRESSION` built from `M` ∈ {`matches`, `matches_glob`,
`matches_regex`} and `E` ∈ {`equals`, `eq`, `==`}: 9 pairs × 6 shapes = 54 rules. All 54 were accepted at load with
no warning. Every expression completed with code 0, and its result was identical in `RULE_INIT` on all 4 TMMs and in
`CLIENT_ACCEPTED` on 2 connections. The result was the same for all nine (`M`, `E`) pairs:

| Shape | Expression | Result (all 9 pairs) |
| --- | --- | --- |
| a0 | `{a} M {a} E 1` | `1` |
| a1 | `({a} M {a}) E 1` | `1` |
| a2 | `{a} M ({a} E 1)` | `0` |
| b0 | `1 E {a} M {a}` | `0` |
| b1 | `(1 E {a}) M {a}` | `0` |
| b2 | `1 E ({a} M {a})` | `1` |

In both shapes the two parenthesised controls differ, so the unparenthesised row is informative. It equals the
left-grouped control every time (a0 = a1, b0 = b1). Bare `matches`, `matches_glob` and `matches_regex` therefore
parse at the same precedence as `equals`, `eq` and `==`, and that tier associates left to right. The rule IDs are
`<M>_<E>_<shape>` with `m`/`g`/`r` for `M` and `eqw`/`eq`/`ee` for `equals`/`eq`/`==`.

### STATE-3 stream IDs (2026-12-08)

Rule on the HTTP/2-to-HTTP/2 virtual:

```tcl
when HTTP_REQUEST {
    set mk [HTTP::header value x-lab-marker]
    set sc [catch {HTTP2::stream} sid]
    # log mk, path, $sc/$sid, HTTP::version
    if {[HTTP::path] starts_with "/local"} {
        set rc [catch {HTTP::respond 200 content "local $mk\n" X-Lab-Local-Stream $sid} r]
        return
    }
}
when HTTP_RESPONSE {
    set sc [catch {HTTP2::stream} sid]
    # log $sc/$sid and the backend's x-lab-backend-stream, x-lab-backend-conn, x-lab-backend-marker
}
```

The backend is a Python `h2` server speaking h2c with prior knowledge. It echoes its own stream ID
(`x-lab-backend-stream`), a connection marker `h2c<N>:<peer port>` and the request marker. The client is Python `h2`
over TLS with ALPN `h2`; ALPN selected `h2` on every connection. Each row uses a fresh client connection, and each
was repeated 3 times with identical results.

| Row | Client stream, path | Backend request | `HTTP2::stream` in `HTTP_REQUEST` | `HTTP2::stream` in `HTTP_RESPONSE` | Backend stream (echoed) |
| --- | --- | --- | --- | --- | --- |
| L | 1, `/local` | none (local response, `server: BigIP`) | 0/`1` | (no `HTTP_RESPONSE`) | — |
| L | 3, `/fwd` | new server connection, server stream 1 | 0/`3` | 0/`1` | `1` |
| F (control) | 1, `/fwd` | new server connection, server stream 1 | 0/`1` | 0/`1` | `1` |
| F (control) | 3, `/fwd` | same server connection, server stream 3 | 0/`3` | 0/`3` | `3` |

In row L the client stream ID (3) and the backend stream ID (1) differ. `HTTP2::stream` returned the client ID in
`HTTP_REQUEST` and the backend's ID in `HTTP_RESPONSE`, matching the ID the backend echoed. Each client connection got
its own server connection: the backend saw one new connection per row, closed when the client connection closed. In
`HTTP_RESPONSE`, `mk` held the forwarded stream's own marker.

### STATE-4 field getters (2026-12-08)

Each getter is read as `[catch {CMD} v]/<$v>` in `LB_SELECTED`, in `LB_FAILED` before and immediately after one
`LB::reselect` (the guard is set first), and in `HTTP_RESPONSE`. `HTTP_REQUEST` selects the dead member explicitly
with `pool P member ADDR PORT`. Pools have no monitor. The echo backend is 192.168.9.80:19984, and nothing listens on
192.168.9.80:19985. 192.168.9.251 did not answer ping or ARP from the client host. Each row used a fresh connection
and was repeated twice with identical results. Every getter completed with code 0.

| Row | Pool and failed member | `LB::reselect` | `LB_FAILED` before → after reselect | Next `LB_SELECTED` | Client |
| --- | --- | --- | --- | --- | --- |
| ports | `pa` = {.80:19985, .80:19984}; .80:19985 | `pool pa member 192.168.9.80 19984` → 0/`` | `/Common/…_pa 192.168.9.80 19985`, pool `/Common/…_pa`, addr `192.168.9.80`, port `19985` → **unchanged** | `/Common/…_pa 192.168.9.80 19984`, port `19984` | 200 from 19984 |
| ports_none | as ports | none | as ports → unchanged | none | RST (`TCP RST from remote system`) |
| addrs | `pb` = {.251:19984, .80:19984}; .251:19984 | `pool pb member 192.168.9.80 19984` → 0/`` | `/Common/…_pb 192.168.9.251 19984`, addr `192.168.9.251`, port `19984` → **unchanged** | `/Common/…_pb 192.168.9.80 19984`, addr `192.168.9.80` | 200 after 12.0 s |
| addrs_none | as addrs | none | as addrs → unchanged | none | RST after 12.0 s (`TCP retransmit timeout`) |
| xpool | `pa`; .80:19985 | `pool pc member 192.168.9.80 19984` → 0/`` | `/Common/…_pa 192.168.9.80 19985`, pool `/Common/…_pa` → **unchanged** | `/Common/…_pc 192.168.9.80 19984`, pool `/Common/…_pc` | 200 from 19984 |

`LB::server` returns `{pool} {addr} {port}` as one list, exactly as the three field forms return them separately.
Immediately after `LB::reselect`, still inside `LB_FAILED`, all four reads report the failed selection. The new
pool, address and port appear first in the next `LB_SELECTED`, and that holds whether the port, the address or the
pool changes. `HTTP_RESPONSE` reports the reselected member. The dead-address rows reached `LB_FAILED` only after
the TCP retransmit timeout, which took 12 s.

### STATE-6 count and touch (2026-12-08)

**Load.** A rule that contained `table keys -subtable $st -notouch -count` and `table keys -subtable $st -count -notouch`
was rejected: `01070151:3: Rule [...] error: …:18: error: ["mismatch option:-count"][table keys -subtable $st -notouch -count]`,
`…:19: error: ["mismatch option:-notouch"][table keys -subtable $st -count -notouch]`. The combined form therefore has
no run-time row, and in part 3 subtable C received no read.

**Counts** (part 1). `kE` stores an empty value and `kM` a marker. Results for both reps:

| Subtable | `table keys -subtable S` | `llength […]` | `table keys -subtable S -count` | `table keys … -notouch` | `llength […-notouch]` |
| --- | --- | --- | --- | --- | --- |
| never set | 0/`` | 0/`0` | 0/`0` | 0/`` | 0/`0` |
| `kE`, `kM` | 0/`kM kE` | 0/`2` | 0/`2` | 0/`kM kE` | 0/`2` |

**Idle refresh** (parts 2 and 3). Keys are set with idle 6 s and lifetime 30 s at t = 0. Membership is observed with
`lsort [table keys -subtable S -notouch]`. The pattern was identical in both reps:

| Part | Subtable | Read at +3 s | Members at +0 s | +8 s | +10.5 s |
| --- | --- | --- | --- | --- | --- |
| 2 | L | `llength [table keys -subtable L]` → 2 | `kE kM` | **`kE kM`** | `` |
| 2 | C | `table keys -subtable C -count` → 2 | `kE kM` | `` | `` |
| 2 | X | none | `kE kM` | `` | `` |
| 3 | L | `llength [table keys -subtable L -notouch]` → 2 | `kE kM` | `` | `` |
| 3 | C | none (combined form rejected at load) | `kE kM` | `` | `` |
| 3 | X | none | `kE kM` | `` | `` |

The listing form `table keys -subtable S` refreshed the idle timer of both keys, including the empty-valued one:
they were still present at +8 s and gone at +10.5 s, after a refreshed deadline of +9 s. The `-count` form and the
`-notouch` listing did not refresh, and those keys were gone at +8 s like the control. Both count forms returned the
same number, and both counted the empty-valued key. All lab subtables were deleted with `table delete -subtable S -all`
and observed empty.

### STATE-8 attached teardown (2026-12-08)

The rule keeps a connection-local sequence counter and uses the client port as connection marker. It logs
`CLIENT_ACCEPTED`, `SERVER_CONNECTED` (with the SNAT port), `SERVER_CLOSED` and `CLIENT_CLOSED`. The client sends
`MK<row><rep>\n` and waits for the backend's `ACK …` before any close, which confirms the backend received the
payload. Each row used a fresh connection and was repeated twice with identical order.

| Row | Client socket | Backend socket | iRule events (sequence, TMM ms from `CLIENT_ACCEPTED`) |
| --- | --- | --- | --- |
| cclose | sends payload, receives ACK, sends FIN; receives EOF 0.2–1.2 ms later; closes | receives payload, sends ACK, receives EOF, closes | 1 `CLIENT_ACCEPTED` +0, 2 `SERVER_CONNECTED` +0, 3 **`CLIENT_CLOSED`** +1–3, 4 **`SERVER_CLOSED`** +2–3 |
| sclose | sends payload, receives ACK; receives EOF at +300 ms; closes | receives payload, sends ACK, waits 300 ms, sends FIN, receives EOF, closes | 1 `CLIENT_ACCEPTED` +0, 2 `SERVER_CONNECTED` +0–1, 3 **`SERVER_CLOSED`** +301–302, 4 **`CLIENT_CLOSED`** +301–302 |
| pre (control, `TCP::collect 4`) | sends `ab`, closes at +500 ms | no connection | 1 `CLIENT_ACCEPTED` +0, 2 `CLIENT_CLOSED` +500–501; `SERVER_CONNECTED` and `SERVER_CLOSED` absent |

On an attached flow, the close event of the side that initiated the orderly close fires first, and the other side's
close event follows in the same millisecond or the next. Both close events fired in every attached row. The
pre-attachment control again shows `CLIENT_CLOSED` alone.

### PERF-3 VM instruction profiling (2026-12-08)

**Availability and interface.** `ltm rule-profiler` exists on 21.1.0.1 build 0.0.26. Its settings are
`vs-filter`, `rule-filter`, `event-filter`, `occ-mask`, `period`, `publisher` and `state`. `occ-mask` accepted the
names `event rule rule-vm cmd-vm cmd var-mod bytecode`. `period 0` is rejected:
`01070712:3: The value (0) is outside the acceptable value set [value equal to or greater than 100] for period`
([interface run 102403](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-interface-20261208T102403Z.txt)).
`tmsh modify … state enabled` followed by `tmsh start ltm rule-profiler NAME` logs `iRule profiler is started` once
per TMM. `tmsh stop ltm rule-profiler NAME` stops it.

**Delivery.**
- With the system `local-syslog-publisher`, the records went to `/var/log/ltm`
  ([interface run 102644](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-interface-20261208T102644Z.txt),
  [its `/var/log/ltm` lines](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-interface-20261208T102644Z.appliance-ltm.txt)).
- With a TCP high-speed-log publisher, each TMM opened its own connection. While the profiler ran, only the four
  `iRule profiler is started` notices arrived (104 bytes); the occurrence records arrived after `stop`
  ([interface run 103032](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-interface-20261208T103032Z.txt)).
  The measured run therefore stops the profiler after each variant and assigns records to batches by client port.
- Records are LF-terminated CSV:
  `time_us,kind,virtual,subject,tmm_pid,flow_id,client_addr,client_port,0,vip_addr,vip_port,0`. The meaning of the
  two `0` fields was not established.

**Counters.** Records carry no execution count, duration or sample counter. The only numeric field is the leading
microsecond time. Within one variant, the first batch's records carry later times than those of the warm1 batch that
ran after it, and the times within a request are 2–5 µs apart. The times are therefore not used as execution timing here; their meaning
is not established. PERF-1/PERF-2 event timing (`timing on`) is a separate measurement and was not enabled in this
run.

**Filters.** The rule filter limits `RP_RULE_*`, `RP_CMD_BYTECODE`, `RP_CMD_VM_*` and `RP_VAR_MOD` to the measured
rule. The unfiltered responder rule's `TMM::cmp_unit` and `HTTP::respond` still appear as `RP_CMD_ENTRY`/`EXIT`
after `RP_RULE_EXIT` in every request. F5 commands (`HTTP::path`, `URI::decode`, `class`) produce both `RP_CMD_VM_*`
and `RP_CMD_ENTRY`/`EXIT`. The Tcl builtins `regexp` and `lsearch` produce only `RP_CMD_VM_ENTRY`/`EXIT`.

**Completeness.** Two batches are truncated, each with a single `iRule profiler stops tracing as the records exceed
limit` record:
- `p2_d2` warm2: 9 of 16 requests.
- `p2_d1x2` warm2: 14 complete requests and one partial request.

In both cases the batch ran on the same TMM as the variant's warm1 batch. The HSL stream delivered one block of
`p2_cn2` warm1 out of order; all 480 records are present, and ordering by `time_us` restores 16 complete requests.
Every other batch is complete. Every complete request of a variant has the identical record sequence in the first and
the warm batches
([summary](../../../scripts/dev/bigip-probes/results/bigip-21-follow-up/PERF-3-vm-profile-20261208T103406Z.summary.md)).

**Per-request sequences.** Inside the measured rule, from `RP_RULE_VM_ENTRY` to `RP_RULE_VM_EXIT`: bytecode
instructions, `[command]` for an `RP_CMD_VM_ENTRY`, and `{name=value}` for `RP_VAR_MOD`. Records/request counts every
record from `RP_EVENT_ENTRY` to `RP_EVENT_EXIT`, including the 4 responder-command records.

| Variant | Records/request | `RP_CMD_BYTECODE`/request | Sequence in the measured rule |
| --- | --- | --- | --- |
| `p1_base` | 10 | 0 | *(none)* |
| `p1_getter` | 20 | 5 | `push1 push1 invokeStk1 [HTTP::path] storeScalarStk {s=/api/health} done` |
| `p1_sw` | 22 | 7 | `push1 push1 invokeStk1 [HTTP::path] push1 starts_with storeScalarStk {r=1} done` |
| `p1_mr` | 22 | 7 | `push1 push1 invokeStk1 [HTTP::path] push1 matches_regex storeScalarStk {r=1} done` |
| `p1_rb` | 22 | 7 | `push1 push1 push1 invokeStk1 [HTTP::path] strmatch storeScalarStk {r=1} done` |
| `p1_ri` | 26 | 9 | `push1 push1 push1 push1 push1 invokeStk1 [HTTP::path] invokeStk1 [regexp] storeScalarStk {r=/api/health /api/ health} done` |
| `p1_rbc` | 25 | 8 | `push1 push1 push1 push1 invokeStk1 [HTTP::path] invokeStk1 [regexp] storeScalarStk {r=1} done` |
| `p2_d1` | 27 | 11 | `push1 push1 push1 invokeStk1 [URI::decode] storeScalarStk {r=/a b/c?d%e} push1 push1 loadScalarStk strlen storeScalarStk {a=10} done` |
| `p2_d2` | 43 | 21 | `… [URI::decode] storeScalarStk {r1=…} push1 push1 push1 invokeStk1 [URI::decode] storeScalarStk {r2=…} … strlen … {a=10} … strlen … {b=10} done` |
| `p2_d1x2` | 33 | 16 | `push1 push1 push1 invokeStk1 [URI::decode] storeScalarStk {r=…} push1 push1 loadScalarStk strlen storeScalarStk {a=10} push1 push1 loadScalarStk strlen storeScalarStk {b=10} done` |
| `p2_cm` | 25 | 10 | `push1 ×7 invokeStk1 [class] storeScalarStk {r=1} done` |
| `p2_cn` | 30 | 13 | `push1 ×6 invokeStk1 [class] push1 invokeStk1 [lsearch] push1 ge storeScalarStk {r=1} done` |
| `p2_cm2` | 25 | 10 | `push1 ×7 invokeStk1 [class] storeScalarStk {r=1} done` |
| `p2_cn2` | 30 | 13 | `push1 ×6 invokeStk1 [class] push1 invokeStk1 [lsearch] push1 ge storeScalarStk {r=1} done` |

The sequences establish the following:
- The boolean `regexp {^/api/} [HTTP::path]` executes as a `strmatch` instruction with no `regexp` command
  invocation. The capture-pattern forms invoke `regexp` as a command.
- `starts_with` and `matches_regex` are single instructions.
- A second `URI::decode` adds a second command invocation and its argument pushes (`p2_d2`), whereas reusing the
  result adds only a `loadScalarStk strlen storeScalarStk` group (`p2_d1x2`).
- `class match … equals` is one `class` invocation. `class names` plus `lsearch -exact` is two invocations and a
  comparison. The data-group size (3 vs 200 records) does not change the sequence.

No per-instruction cost is attributed, because the records carry no execution cost.
