# Items 495, 118b and 119

## Pause state, 7 December 2026

The crate-split handbacks 291, 293, 294, 317 and 295 are complete. The
latest code checkpoint is `7fc32e52a9`. It passed all 55 workspace gates,
the touched-crate Clippy checks and the pinned report WASM checks. The
full five-suite failset and interpreter checkpoint is `ebe60a83fa` in
[the plan](../../plan.md). Repeat that full pass after 495, 118b and 119
meet their done-when lines.

Item 495 has 154 pending memo dispositions, including the two entries for
the temporary frame-clobber cache. The exact restoration passed the
earlier warm-repeat regression check. A permanent replacement and the
other latency workloads remain open. Item 118b has 142 vocabulary
comparisons. Item 119 has 421 historical reference rows and three
[registered BIG-IP 21.1 questions](../../../../../evidence/bigip/questions/README.md)
for the capture and live-evidence handoff. The Now 5 follow-ups remain in
their existing plan order.

## Item 495

The process-wide expression parser cache had no callers. Removed it and
kept the F5 grammar coverage through the public profile-aware parser. The
builtin slot check now reads the selected baseline image on demand. The memo
ledger decreased from 248 rows covering 297 sites to 245 rows covering 294
sites. At that checkpoint, `cargo xtask memo-type` passed and `--enforce`
reported 182 delete/input rows.

The next cleanup removes the iRule source capture counter. The MCP test
still checks the generated event, pool, data group and command inventories,
multi-TMM detection and script setup. That checkpoint had 244 rows and
293 sites.
The focused MCP test and all 52 workspace gates passed.
The next batch removes two unused variable-escape trait sets and one
write-only taint solve counter from `tcl-unit` test builds. The ledger has
242 rows and 290 sites, with 18 constant, 45 state, 111 delete and 68 input
dispositions. The three removed sites were all gated by `cfg(test)`.
All 219 `tcl-unit` library tests passed. The compiler integration
variable-escape run passed 106 tests and reproduced the same seven Now 5
failure names. The isolated taint replay passed.

The SpecTcl loader binds each body's words through a caller-owned geometry
receipt. It checks captured text, the parent-local range and the original
root range against the parsed child image once per shared buffer. Coherent
rows reuse that receipt. Separately allocated words follow the same full
checks as the single-word API. The ledger has 241 rows covering 289 sites.
`memo-type --enforce` reports 178 pending delete/input dispositions. Five
source-geometry tests, the three shipped-pack golden tests, two cache
round-trip checks, targeted Clippy and all 53 workspace gates passed.

A same-runner spot check compared six fresh processes per build of the
test-profile `xtask gen-bundled-environments --check`. Output matched byte
for byte. Unpinned median wall times were 0.931 s before and 1.093 s after.
With both builds pinned to the same CPU, median child CPU times were 0.735 s
and 0.698 s. The pinned wall-time ranges overlapped (0.693–0.985 s before,
0.644–0.968 s after). The 106a release latency requirement remains open.

The deferred-write scans now hold their analysis results in ordinary
mutable scan state. The first use still triggers each computation, so a
module with no qualifying use skips the corresponding analysis. The
ledger has 239 rows covering 285 sites. The public
`unit_p11::deferred_writes` compiler integration run returned the same
seven passes and eleven named failures before and after the change.
`memo-type --enforce` reports 176 pending delete/input dispositions.
Formatting, strict `tcl-lowering` Clippy and all 53 `make xtask-gates` checks
passed.

Original math-function queries keep the first token reconstruction result
in the mutable site walk. The first uncached word requests a stamp and the
walk retains a missing result. The public realm test queries two conditions
separately and together. The same Tcl witness selected the second branch on
all five pinned C Tcl releases and Jim.

The W211 and W220 scans each retain the report from their first request,
including an absent report. W220's two checks use the same result. Original
command-table timers take their source-phase flag from the start-up
environment snapshot. The six existing math-function integration tests
and the new region test passed. The wider compiler dataflow run reproduced
all 182 passes and the same 42 failure names at `56a355c546`. With the
trace variable set to an empty value, a public math-function case emitted
the same 32 lookup, 448 original geometry and 64 source phase records.
The ledger has 235 rows covering 281 sites. `memo-type --enforce` reports
172 pending delete/input dispositions.
Formatting and strict Clippy for the touched crates passed.
The report WASM rebuilt at 25,401,534 bytes, matched a second build byte
for byte and passed the blob URL query smoke test.

The analyser allocates the finite `foreach` reporting stack on first entry.
The restoration guards still share that stack and restore their frame or
iteration when they drop. All three Jim integration cases and the Tcl
class-factory regression passed. The ledger has 234 rows covering 280
sites, including 171 pending delete/input dispositions.
Formatting and strict `tcl-diagnostics` Clippy passed.
The report WASM rebuilt at 25,401,370 bytes, passed its byte check and
queried a BIG-IP pool in the blob URL smoke test.

W113 reads the original default registry by exact spelling. Native source
traversal carries the original variable operands with its boxed argv, and
completion routing reads that receipt. The iRules declaration path keeps
its receipt for the duration of the call. The inventory has 232 rows
covering 278 sites and 169 pending delete/input dispositions. Focused
compiler runs reproduced all 37 passes and the same five `it_4` failure
names at `3c240505e8`. Formatting and strict Clippy for `tcl-binding` and
`tcl-diagnostics` passed. The report WASM rebuilt at 25,398,732 bytes,
passed its byte check and queried a BIG-IP pool under a blob URL.

The Jim surface publishes its authored `info` members and their original
name order. The native namespace command uses a private declaration identity
for its table receipt. The existing Arc-owner path retains its API and
ownership checks. The measured cache payload occupies 48 bytes on this host,
up from 40, with the same alignment. Both focused crate tests, all six VM
integration cases and the standalone native namespace test passed.

The full analyser walk owns its optional workspace trace. A public
`tcl symbols --json` run produced identical output with tracing unset, set
to an empty value and set to `1`. Both enabled runs counted five commands
in each of the nine phases, matching the prior build. Existence analysis
retains a bounded substitution clobber table for the duration of one scan.
The site reads keep their original depth and syntax checks, and reuse
results within the scan. The compiler existence witness replay reproduced
all eight passes and the same six failure names at `09ead6e423`. The
substituted-body witness agreed with all five pinned Tcl releases and Jim.
All six CLI dialects disassembled the namespace and expression witness,
and the pinned interpreters agreed on its output. The 156 corpus outputs
matched the previous Now 5 checkpoint byte for byte, including its known
Tcl 8.4 difference from item 283 for `library/readfile.tcl`. Formatting,
strict Clippy and all 55 workspace gates passed on top of `3a02661d8a`.
The inventory has 227 rows covering 273 sites. `memo-type --enforce`
reports 164 delete/input dispositions pending. The report WASM rebuilt at
25,376,169 bytes, passed its pinned byte check and queried a BIG-IP pool
under a blob URL.

Conditional declaration ownership now borrows the input frame and namespace.
The standalone comparison matched 6,552 checks across 234 frame shapes.
The declaration-preview and incomplete-body integration replay reproduced
seven passes and the same five failure names at `074ce99198`. The inventory
has 226 rows across 272 sites, with 163 delete/input dispositions pending.

The logical procedure walk publishes its parameter source prefixes with the
completed procedure card. The registry reads deferred-write tracing from
the start-up snapshot and uses an immutable roster for Jim 0.84 stock
admission. The pinned Jim interpreter reported all 149 stock names.
The focused compiler replay reproduced 74 passes and all 18 existing
failure names at `ebe60a83fa`. The CLI produced identical diagnostic JSON
with the trace flag unset, empty, nonempty and non-UTF-8. Trace output
appeared for the three present values. The Jim effective semantics test
covered rooted and relative stock names, invalid spellings and build
selection. The ledger has 223 rows across 269 sites. `memo-type --enforce`
reports 160 delete/input dispositions pending.

The source walk records Jim continuation candidate ordinals in encounter
order. Selected origin and namespace views rebuild the index when point
ordinals change. The advice still checks the exact origin, baseline and
publication ownership at use. The standalone comparison covered 194
observations through selection, cloning and changed ownership. Pinned Jim
returned `7` from the class method witness. The rename observer reads its
runtime trace flag from the start-up snapshot. The compile-time trace stays
independent. Sixteen launch combinations matched the old observer output.
All 13 Jim integration cases passed. Origin and retained-body tests matched
the previous 11 passes and the same one failure. Public rename tests matched
the previous 25 passes and the same six failure names. Formatting and
strict Clippy for the touched crates passed, as did all 55 workspace gates.
The two retirements leave 221 rows covering 267 sites and 158 pending
delete/input dispositions.

The deferred-entry walk owns a lazy namespace index for each reached command
table. It reuses the index through the fixpoint, called bodies and retained
layouts. A standalone comparison matched 24 cases, including republished
outcomes and separate table owners with equal contents. Tcl 8.4–9.1 and Jim
agreed on the republished procedure witness. The baseline lookup trace now
uses the measured interval already recorded for baseline geometry. It keeps
the existing phase labels and lookup counts. The three retirements leave
218 rows covering 264 sites and 155 pending delete/input dispositions.
The focused compiler slice reproduced 39 passes and the same 21 failure
names. Formatting, strict Clippy for the touched crates and all 55 workspace
gates passed.
The public CLI produced identical diagnostic JSON with tracing on or off
and matched the previous revision on both witnesses. Thirty deferred index
trace rows and fourteen lookup count rows matched. The lookup interval and
the baseline geometry interval also matched within the new run.

Import-slot resolution shares one mutable document-order slot through
export checks and the alias lifecycle fold. Token collection puts entered
script ranges and its lazily constructed formal index on the mutable walk
that already owns its output. The coarse walk skips the index. The two
changes bring the current ledger to 218 rows covering 264 sites, with 155
pending delete/input dispositions after the frame-clobber restoration.
The selected public LSP tests matched the `ebe60a83fa` checkpoint by name
and status. The `core_units` target had 251 passes and the same 18
failures, and `it_2` passed all 83 selected tests. The native server
returned the same 38 coarse and 39 enriched tokens as the earlier build,
with byte-identical wire arrays for the nested script witness. Formatting,
strict Clippy for the two touched crates and all 55 workspace gates passed.
The pinned report WASM matched the shipped bytes and queried a BIG-IP pool
under a blob URL. The tracked-size check passed.

The W210 analysis removed its thread-local step counter. The staged
conditional and loop tests check the public diagnostics at 30 and 60
stages, and the 20/40 timing ratio and the switch timing test still run.
The two renamed cases passed at `ebe60a83fa` and were absent from both the
checkpoint failure list and the reconstructed item 283 list. The switch
check keeps its historical name. Forty-eight invocations across Tcl
8.4–9.1 and Jim agreed on the two outcomes of each witness. The focused
compiler selection reproduced 14 passes and the same two checkpoint
failures. The rebuilt CLI produced byte-identical diagnostic JSON on all
four fixtures. The ledger has 217 rows covering 263 sites, with 154
dispositions pending.

The public source timeline producers do not know which suffix queries will
be requested. The module CFG builder knows when it needs a suffix. The
shared `entry_after` method still uses the lazy cell so a timeline without a
suffix consumer skips the joins and repeated callers reuse them.

Standalone lowering can assemble an environment context for an arbitrary
caller-supplied command store. Its modules expose the assembled context,
and `ResolvedAnalysisInput` compares the context by identity. Reassembling
per snippet repeats descriptor filtering and changes that public identity.
The explicit-input paths already carry the context. The standalone memo
needs an equivalent owner that preserves supplied-store identity and the
existing refusal for missing overlays.

The incomplete-header lookup needs the exact source extent from the
declaration site to the end of its layout row. The same receipt must arrive
from compiler preflight, lexical recovery and source-point entry. The
nested-word lookup needs the original parser result to travel with its
consumers. Its current `SourceSite` supplies span and provenance. The
source-function phase trace spans public memo callbacks and synchronous
Salsa misses. Moving it to the compilation input requires passing the
same trace through the callback and the public function constructors,
including nested attribution on unwind.

The variable-cell work counter still measures the marginal growth of repeated
procedure calls in `tcl-compiler-it`. A direct table test using a caller-owned
`Clone` counter can measure copied payloads. The compiler workload also
measures the extra table walks from call ownership and context reuse. The
existing counter stays pending until a replacement protects that bound.

Thread each input from its caller or delete the memo as listed in the
[design](../../../../design/compiler/crate-split/14-caching.md).
`RetainedModules` remains the explicitly documented `tcl-db` exception pending
item 274. The first 106a release benchmark ended during compilation on the
release-only optimiser warning corrected in `3ea9f1ddab`. The hosted retry
built that revision and uploaded the merged measurements. [First run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47678742189) · [Retry](https://github.com/bitwisecook/tcl-lsp/actions/runs/47679474927)

| Hosted release measure | Now 1 `da72a72339` | Now 5 `3ea9f1ddab` |
| --- | ---: | ---: |
| Small workspace cold analysis, ms | 1,553.63 | 1,303.04 |
| Small workspace warm point query, p95 ms | 5.14 | 9.24 |
| Small workspace point query after edit, p95 ms | 120.27 | 145.68 |
| Native LSP server, bytes | 118,683,112 | 208,234,464 |
| VM empty-loop workload, p95 ms | 62.92 | 259.43 |

The small, source and large cases used different CPU models between the
two runs. The 11 VM process workloads all took longer across separate
runners with the same CPU model. Both large scans timed out and both source
runs accepted zero of 20 warm and after-edit requests. The retry's Tcllib
runner shut down with exit 143 after fetching the source. The native server
grew by 75.5% across the two revisions. A WASM server size requires a
separate build. Keep the 5% cache decisions open until there is a
controlled measurement of the deletion batch. [Now 1 run](https://github.com/bitwisecook/tcl-lsp/actions/runs/45997018051) · [Now 5 run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47679474927)

The existing paired workflow measures a different corpus. To close the
cache latency gate, run both locked release binaries on one runner with
the same split-baseline workspaces and verified Tcllib tree. The saved
source-workspace results contain only a generic invalid-response error.
The harness now records bounded shapes and locations for rejected source
replies and process state, RSS and log tails for scan timeouts. Twenty
harness tests and Ruff passed. `split_baseline.py --compare` verifies the
paired runner and workload metadata and calculates deltas for complete
matching results. Thirty-one targeted tests and the pinned lint and type
checks passed. The manual `split-baseline-paired` job builds and measures
both revisions on one runner and retains the available comparison, logs
and exit statuses. Actionlint and the workflow shell checks passed. The
release remeasurement was dispatched with the Now 1 baseline `da72a72339`
and the Now 5 checkpoint `7ec46ce3ca`. On 7 December the hosted job finished
its release build step and the measurement process exited 143. GitHub
skipped the comparison and upload steps, so the run supplied no usable
latency data or artifact.
[Paired release run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47771799825)

The paired workflow accepts individual workloads. Its optional 687-line
probe compares fresh calls to the public analyser within each process and
uploads those receipts before Tcllib preparation and the other workloads.
All 54 performance-script tests, Actionlint and the workflow shell smoke
passed. The small-workspace and repeat pair completed on one runner with
Rust 1.100.1, comparing Now 1 `da72a72339` with `1ab4d6eae3`. Both release
builds and both measurements exited zero. Recomputing each comparison from
the archived samples reproduced the published JSON byte for byte.

| Release measure | Now 1 | Candidate | Change |
| --- | ---: | ---: | ---: |
| 687-line Tcl 9.0 analyser cold call, ms | 1,286.20 | 1,204.98 | −6.32% |
| Same analyser, median of 20 fresh calls, ms | 748.78 | 705.54 | −5.77% |
| Small Tcl 8.6 workspace cold scan, ms | 1,353.40 | 1,052.40 | −22.24% |
| Small workspace warm point query, p95 ms | 11.37 | 8.94 | −21.35% |
| Small workspace point query after a one-line edit, p95 ms | 134.67 | 152.78 | +13.45% |

The analyser reported 21 diagnostics with matching signatures throughout.
The after-edit median also increased, from 128.11 ms to 147.84 ms. The
after-edit comparison exceeds the proposed 5% threshold. It spans the
whole split and leaves cache attribution open. The successful run covered
the small workspace and the repeated analyser; the large, source, Tcllib
and engine cases still lack a complete same-runner replay.
[Bounded release run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47783931097) ·
[Analyser artifact](https://github.com/bitwisecook/tcl-lsp/actions/runs/47783931097/artifacts/16048553151) ·
[Small workspace artifact](https://github.com/bitwisecook/tcl-lsp/actions/runs/47783931097/artifacts/16049145664)
The explicit small paired run also saves per-edit phase durations for both
revisions. Phase rows come from the same accepted replies as the original
timing row. The publication phase measures when the client observes the
exact-version diagnostics at its existing polling barrier. Diagnostics
can arrive during the preceding semantic-token request. The phase
receipt leaves compiler attribution open. All 55 performance-script
tests, Ruff, ty, Pyright, Actionlint and the workflow shell smoke passed.
The phase rerun completed on the same baseline and candidate. Both sides
accepted all 20 edits. The recorded totals reproduce the primary timing
row's median and p95 exactly. Recomputing the overall comparison
reproduced the archived JSON byte for byte.

| Small edit phase, ms | Now 1 median | Candidate median | Now 1 p95 | Candidate p95 |
| --- | ---: | ---: | ---: | ---: |
| Send notification | 0.06 | 0.06 | 0.07 | 0.07 |
| Semantic-token request | 46.74 | 46.32 | 47.50 | 47.04 |
| Observe publication readiness | 30.65 | 30.70 | 30.73 | 40.84 |
| Definition request | 49.14 | 51.42 | 52.61 | 57.42 |
| Total | 126.05 | 129.41 | 135.00 | 143.82 |

The total p95 increased by 6.53%, compared with 13.45% in the first
successful pair. The median increased by 2.66%. Six candidate samples
waited over 40 ms for the client to observe publication, compared with
one baseline sample. The samples show longer waits at the existing
polling barrier and longer definition responses in the tail. Each
percentile uses its own ranked samples. Compiler and cache attribution
remain open.
[Phase measurement](https://github.com/bitwisecook/tcl-lsp/actions/runs/47798149724) ·
[Phase artifact](https://github.com/bitwisecook/tcl-lsp/actions/runs/47798149724/artifacts/16052577649)

The paired `source` workload compared Now 1 `da72a72339` with `ebe60a83fa`
on one release runner. Both builds and both measurements exited zero. Local
recomputation matched the hosted comparison byte for byte. One cold scan
per side measured 1,503.41 ms and 1,102.60 ms (−26.66%). A restart scan
measured 1,171.45 ms and 1,122.42 ms (−4.19%). Formatting across 20 accepted
requests changed from 1.738 ms to 1.673 ms at p95 (−3.78%).

Each revision returned `null` for all 20 warm definitions, all 20 reference
collections and all 20 definitions after an edit. Those rows have no accepted
samples and no latency comparison.
[Source run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47824002512) · [Source measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47824002512/artifacts/16065855273)

A local protocol probe on `9183017a2f` varied the source path, call location,
provider document state and position within the command word. The nested
call returned `null` for definitions and references in every case. Moving
the call to the top level restored both expected reference locations for
literal and computed source paths, with the provider open or closed.
Definitions still returned `null`. The original nested fixture prints `7`
on Tcl 8.4–9.1 and Jim. The release workload above still has no valid
navigation timings.

The paired `large` workload used the same product revisions and compared
results from one release runner. Both builds and measurements exited zero,
and local recomputation matched the hosted comparison byte for byte.
Each revision reached the 600-second wait limit for the workspace-scan
completion notification on cold start and restart. All four server
processes were still alive. At the cold timeout, resident memory was
7,243,124 KiB for Now 1 and 7,754,384 KiB for the candidate. At the restart
timeout it was 7,247,384 KiB and 7,689,544 KiB. Navigation and formatting
were never reached. The only accepted timing row was server initialisation,
which had one observation per revision (14.534 ms and 15.629 ms).
[Large run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47832513795) · [Large measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47832513795/artifacts/16071304524)

The 7 December workspace checkpoint records the completed gates, interpreter
comparisons and the five failset comparisons from the same candidate revision.
[Plan](../../plan.md)

The paired small-workspace and repeat-analyser run compared `9183017a2f`
with Now 1 `da72a72339` on one release runner. All builds and measurements
exited zero. Local recomputation matched both archived comparisons byte for
byte. Both analyser revisions produced the same 21 diagnostic signatures.

| Measurement | Now 1 | Candidate | Change |
| --- | ---: | ---: | ---: |
| 687-line analyser cold, ms | 1,280.09 | 1,201.78 | −6.12% |
| 687-line analyser repeat median, ms | 683.65 | 1,121.84 | +64.10% |
| Small workspace cold scan, ms | 1,202.23 | 1,001.81 | −16.67% |
| Small workspace warm definition p95, ms | 8.59 | 9.26 | +7.78% |
| Small workspace definition after edit p95, ms | 128.93 | 125.34 | −2.78% |
| Small workspace formatting p95, ms | 1.295 | 1.424 | +9.95% |

The first repeat took 1,116.44 ms on Now 1 and 1,110.19 ms on the candidate.
Repeats 2–20 then took 680.96–697.44 ms on Now 1 and 1,113.52–1,132.13 ms
on the candidate. A previous candidate, `1ab4d6eae3`, reached a similar
lower range on its paired runner. The current repeat regression exceeds
the proposed 5% threshold. Both small-workspace after-edit runs accepted
20 responses. Their p95 definition-response phase changed from 52.39 ms
to 48.52 ms, while the p95 client publication wait was 30.63 ms and
30.65 ms. Reference collection median changed from 31.45 ms to 33.24 ms
(+5.69%) and p95 from 32.90 ms to 34.20 ms (+3.95%). The comparisons
leave individual memo attribution open.
[Paired release run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47868413531) · [Repeat measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47868413531/artifacts/16088006668) · [Small workspace measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47868413531/artifacts/16086492769)

The earlier repeat-only pair, `1ab4d6eae3` to `ebe60a83fa`, reproduced the
change. The repeat median rose from 548.48 ms to 921.58 ms (+68.02%).
The later pair, `ebe60a83fa` to `9183017a2f`, moved from 881.23 ms to
889.85 ms (+0.98%). Both sides in each pair produced the same 21 diagnostic
signatures. Local recomputation matched both archived comparisons byte for
byte. The regression was present before the dependency refresh.
[Earlier interval](https://github.com/bitwisecook/tcl-lsp/actions/runs/47881890893) · [Later interval](https://github.com/bitwisecook/tcl-lsp/actions/runs/47881898156)

A tighter pair compared `3a02661d8a` with `35e88ad735`, the commit that
moved substitution clobber work into existence scans. The repeat median
rose from 531.06 ms to 886.30 ms (+66.89%) and cold time rose from 905.14 ms
to 935.41 ms (+3.34%). From repeat 2 onward the parent took 526.84–537.85 ms
and the child took 877.96–896.15 ms. The 21 diagnostic signatures matched,
and the comparison reproduced the archived bytes. This isolates the commit.
[Frame-clobber interval](https://github.com/bitwisecook/tcl-lsp/actions/runs/47886198934) · [Repeat measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47886198934/artifacts/16091906589)

A local release comparison held the other changes in `35e88ad735` fixed
and restored only `existence.rs` and `frame_clobbers.rs` from its parent.
On the same CPU, in two opposite run orders, restoring those files yielded
medians of 711.66 and 706.44 ms for repeats 2–20. The published files
yielded 1,628.19 and 1,187.15 ms. The two versions kept all 21 diagnostic
signatures. These runs reproduce the effect of replacing the process-wide
substitution clobber cache with one owned by each existence scan.

A third local variant shared the clobber maps across the rounds of one
solver driver. It matched all diagnostic signatures. Its medians were
1,134.00 and 1,164.24 ms, compared with 707.89 and 719.55 ms for the
restored files in the same experiment. The published files measured
1,706.97 and 1,134.14 ms. The driver-owned variant still exceeded the
latency threshold. The experiment remains in scratch.

A fourth local variant shared the driver maps and read the top-level
script immediately after lowering the substitution. It skipped the
module's final metadata and observer passes. On one CPU, in opposite run
orders, repeats 2–20 took 1,248.48 and 1,146.09 ms. The retained-cache
control took 749.31 and 678.12 ms. The driver variant with full module
finalization took 1,387.70 and 1,114.54 ms. All six runs agreed on the 21
diagnostic signatures. Reading the script earlier still missed the warm
threshold in both orders.

The earlier two frame-clobber files are restored on `work` as a temporary
performance fix. The cache's `Mutex` and `OnceLock` entries are again
pending deletion. The ledger contains 220 rows covering 266 sites and 157
pending dispositions. Item 495 still needs an exact owner for the clobber
facts and a passing release comparison for that replacement.
The focused compiler run reproduced 14 passes and the same 18 failure
names. The substitution witness printed `no` with every pinned Tcl release
and Jim. Formatting, strict `tcl-analysis` Clippy and all 55 workspace gates
passed. The report WASM rebuilt at 25,538,566 bytes, passed its pinned byte
check and queried a BIG-IP pool under a blob URL.

The release confirmation compares the exact restoration `9ecc737a43` with
Now 1 `da72a72339` using the same pinned repeat fixture.
The original dispatch remained queued without any jobs through an Actions
outage. Its replacement started with the same exact baseline and candidate.
The replacement's `acea613545` harness has identical benchmark workflow,
scripts and toolchain files.
The replacement completed both release builds and the same-runner probe.
Cold time moved from 997.59 ms on Now 1 to 931.14 ms with the restoration
(−6.66%). The repeat median moved from 570.04 ms to 536.16 ms (−5.94%).
All 21 diagnostic signatures matched, and the local recomputation matched
the archived comparison byte for byte. The repeat workload clears the
5% regression bound for the temporary restoration. Item 495 still needs
a permanent replacement and full latency coverage.
[Replacement run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47909377991) · [Repeat measurements](https://github.com/bitwisecook/tcl-lsp/actions/runs/47909377991/artifacts/16100978906) · [Original dispatch](https://github.com/bitwisecook/tcl-lsp/actions/runs/47899762540)

## Item 118b

The base identities, field defaults and profile defaults are immutable
embedded data. Exported values and row order matched the previous public
APIs for all 7,669 identities, 1,780 field-bearing objects and 73 profile
types. `cargo test --locked -p tcl-bigip-schema -p tcl-expr` passed all
215 tests including the expression doctest.

The graph and document-link readers use schema annotations for five flat-list
cases. Three annotations sit on the LTM virtual property descriptors. The two
firewall cases use compatibility annotations for spellings without a matching
property descriptor. Existing target selection and token ordering are kept.
All 81 existing BIG-IP integration tests and the new repeated-link test
passed. All 172 query tests passed and the schema check reported the same
798 kinds and 79 reference gaps. The recount lowered `graph.rs` from 33
to 30 and left 213 vocabulary sites in `tcl-bigip`.
The ratchet check, strict Clippy for the touched BIG-IP crates and
formatting passed.

Two attachment lists now select the keyed reader from their Profile and
Persistence descriptors. The `persist` annotation selects the top-level
list, alongside the metadata boolean of the same spelling. All 82 BIG-IP
integration tests passed before and after the change, and all 172 query
tests passed. The schema check retained 798 kinds and 79 reference gaps.
The recount lowers `graph.rs` from 30 to 28 and leaves 211 vocabulary sites.
Formatting, strict Clippy and the vocabulary ratchet passed. The report
WASM passed its byte check and queried a BIG-IP pool under a blob URL.

`gen-bigip-model --check` verified `model/gen/pem.rs` and rejected an injected
change without rewriting it. Regeneration restored the original bytes.
Formatting, strict xtask Clippy and all 54 workspace gates passed at that
checkpoint. The rule runs under `xtask-check` and `make generate`.

The expanded generator also covers `model/gen/auth.rs` and
`model/gen/net.rs`. An independent static check reproduced all three files
byte for byte and matched all 31 records to the ordered legacy Python
annotations. Model-only fields, type overrides and the empty login-failures
record are explicit. The compiled check reproduced all three model files
byte for byte. It detected a temporary edit to `net.rs`, and regeneration
restored its original contents.
Formatting, strict xtask Clippy and all 54 workspace gates passed.

GTM and sys add 32 records. The compiled generator reproduced all five
model files byte for byte. Its check caught a temporary edit to `sys.rs`,
and regeneration restored the original bytes.
Formatting, strict xtask Clippy and all 54 workspace gates passed.

The offline model generator covers all 152 typed records in nine modules
and their export index. It derives the 144 placed variants and their
forwarding code from 530 historical placements. The same resolved fields
drive canonical JSON and scalar parsing. Typed dispatch uses 511 routes
and 532 strict header spellings, retaining the historical order and
quote-aware fallback. The compiled generator reproduced all fourteen
outputs byte for byte. The check caught temporary edits to canonical JSON
and dispatch, and regeneration restored both files. All 83 BIG-IP
integration tests, strict xtask Clippy, formatting and all 55 workspace
gates passed.

The LTM virtual source-address-translation descriptor selects the SNAT
graph reader. Graph and document links borrow the target from the same
`SnatMode` grammar used by the typed value. The vocabulary ratchet subtracts
five `graph.rs` sites and leaves 206 overall. The document-link test
checks the resolved pool kind, the exact source span and last-pool selection.
The automap, unknown-mode and missing-pool cases return no links.

Typed strict header widths and route selectors now belong to the schema.
The model's existing dispatch APIs use generated typed matches. The
parser driver retains its ordering and fallbacks. Standalone replay
matched all 511 positive placements and 48,175 strict header inputs,
including quoted paths and schema-only fallbacks. Removing the 16
dispatch comparisons leaves 190 sites across `tcl-bigip`. All 27 model
parser integration tests passed.

The schema classifies broad profile families from 24 declared LTM
descriptors and two historical spellings, preserving the public model enum.
The TMSH delta emitter uses typed pool members and the shared block kind
mapping. All 29 model parser and emitter integration tests passed,
including legacy profile classification, granular pool-member deltas and
reverse include ordering. Both focused F5 CLI cases passed. The generator
left all 14 existing model outputs byte-identical while regenerating the
schema classifier. These changes retire nine vocabulary comparisons,
leaving 181 across `tcl-bigip`.

Monitor graph and document-link discovery use the authored target family
and retain the generic GTM pool compatibility case. The four historical
monitor selections and list and block precedence matched across 12,387
standalone selector comparisons. The public link test covers relative
monitor paths, same-name LTM and GTM monitors, and the generic, concrete
and nested pool cases. It passed with all 86 BIG-IP integration tests.

The schema selects the compound client SSL and firewall rule-list readers.
Server SSL retains its historical certificate block selection. The public
links check accepts server SSL and firewall rule lists and rejects those
forms in HTTP profiles and firewall policies. The policy operator type
owns each parser's accepted spellings and the evaluator classifies once.
Standalone parity covered 1,444 input bodies across the two parsers and
5,880 exact old-versus-new evaluator traces. The parser and evaluator tests
passed through their public entry points.

Full and delta TMSH emission share a typed kind order. The schema owns the
exact include tokens and their bare LTM delta keys. The emitter retains
object placement, subtype rendering and reverse caller order for deletes.
The standalone comparison matched command bytes and counts across 1,272
observations. The emitter ratchet falls from 20 sites to two model placement
checks. All 30 parser and emitter integration tests passed.

SSL certificate links use the same nested field names as the SSL schema.
The last matching value still supplies each certificate, key and chain link.
The standalone comparison matched graph exports and document links across
64 cases. The pool parser selects its member and monitor fields from the
pool schema. The tokenizer still chooses the last occurrence and carries
the original source offsets. The standalone pool comparison matched
values and spans across 640 cases. Eight focused parser tests and all 13
selected BIG-IP links and references tests passed. The three pool member
cases now read the typed members from the public configuration parser.

The AFM rule and endpoint field names are shared between the authored
schema and the typed value, graph and document-link readers. The public
link case checks exact last-block selection and both kinds of referenced
list. A standalone replay matched 13,824 inputs, including duplicate,
unknown and malformed fields. All 84 affected descriptor entries retained
their field names and order. The 16 selected BIG-IP graph and document-link
tests passed on the combined changes.

Twelve bespoke net and GTM named overrides use the authored schema route.
The generated fallback keeps its position and continues to handle the
other names. The standalone replay matched 3,456 route observations. The
public before-and-after parser matched all 49 typed and 49 generic rows
across three checked-in fixtures. All four model-dispatch tests and the
four firewall value tests passed. The compiled BIG-IP schema reproduced
all 668 historical reference rows byte for byte. Formatting, strict
touched-crate Clippy and all 55 workspace gates passed. The report WASM
rebuilt at 25,537,397 bytes, passed the pinned byte check and queried a
BIG-IP pool under a blob URL. The tracked-size check passed.

The largest remaining pins are `parser/bespoke.rs` (21), `value/policy.rs`
(20) and `graph.rs` (15). The ratchet leaves 142 comparisons.
The final gate needs zero sites and a working
`gen-bigip-model --check`.

## Item 119

`cargo xtask generated-provenance` registers 33 generated outputs.
`--strict` still reports the historical BIG-IP reference file, which holds
421 rows.
A new unregistered generated header failed the default gate. SpecTcl
`gen-equivalence-packs --check` is in the batch gate, and `make
check-posix-tables` compares fresh output from pinned Tcl source.

The Rust profile-default importer reads an explicit private SCF capture. Its
`--check` passed against a scratch export and detected a changed release.
The owner limited live regeneration and verification to BIG-IP 21.1 on
6 December 2026. Preserve 17.1 as the historical comparison fixture. The
owner has the 21.1 capture and manifest locally and will handle
capture-dependent work in a separate session. The [provenance record](../../evidence/bigip-data-provenance.md)
links the recovered historical Python implementations.

The [BIG-IP question register](../../../../../evidence/bigip/questions/README.md)
provides the 21.1 handoff for the owner-supplied base-object capture and
shipped manifest, the profile-default import, and ambiguous reference edges.

The initial descriptor projection agreed on 248 complete rows and found
420 historical and 382 projected rows without an exact match. The monitor
`defaults-from` generator replaces the first audited cohort, 40 LTM and 31
GTM rows. All 668 public rows match the previous table in order, including
their target lists. An independent comparison of both compiled public tables
matched byte for byte. The generator detected a temporary edit and restored
the original bytes. All three schema object-query tests, the monitor parent
validator test and the registry-reference query test passed. The validator
accepted a parent of the declared monitor kind and reported missing and
incompatible parents for both modules. Formatting, strict Clippy for the
BIG-IP crates and xtask, and all 55 workspace gates passed. The report WASM
rebuilt at 25,398,759 bytes, passed its byte check and queried a BIG-IP pool
under a blob URL.

The same gate covers all eight GTM Wide IP record types. It derives
`last-resort-pool` and `pools` targets for each record type. It also derives
`defaults-from` for nine LTM persistence profiles. The three generated
cohorts cover 96 rows. The compiled public table matched all 668 original
rows byte for byte. All 85 BIG-IP and 12 query integration tests passed,
along with all 34 schema tests. Formatting, strict Clippy and all 55
workspace gates passed on the fast-forwarded code. The report WASM rebuilt
at 25,390,278 bytes, passed the pinned byte check after the native-model
update and queried a BIG-IP pool under a blob URL. The 572 historical rows
remained under strict provenance at that checkpoint.

The profile and analytics cohorts add 65 inheritance and 37 device-group
rows. Three schema-only edges retain their historical absence through
explicit compatibility selectors. Five generated cohorts now cover 198
rows, with 470 remaining in the historical table. The compiled public table
matched all 668 original rows byte for byte. All 85 BIG-IP and 12 query
integration tests and all 36 schema tests passed. Formatting, strict
Clippy and all 55 workspace gates passed. The report WASM rebuilt at
25,371,777 bytes, passed its byte check and queried a BIG-IP pool under
a blob URL.

The next cohorts derive 11 traffic-group, seven PEM and WOM inheritance,
three GTM listener-rule, ten top-level route-domain and two LTM SNAT pool
edges from their descriptors. The compiled public table matched all 668
original rows byte for byte, including sections and target order. It now
has 231 generated rows. All 85 BIG-IP and 12 query integration tests
passed, along with all 40 schema tests. Formatting, strict Clippy and
all 55 workspace gates passed. The report WASM rebuilt at 25,376,216 bytes,
passed its pinned byte check and queried a BIG-IP pool under a blob URL.

Two route-domain rows now derive their sections from the authored
`explicit-proxy` and `scrubber-rt-domain` property blocks. The generator
checks section membership before emitting either row. The focused schema
test and all 40 schema tests passed. The compiled table reproduced all
668 original public rows byte for byte. It now has 233 generated rows.
Formatting, strict Clippy and all 55 workspace gates passed. The report WASM
rebuilt at 25,386,311 bytes, passed its pinned byte check and queried
a BIG-IP pool under a blob URL.

The generator adds three top-level inheritance edges for API protection and
APM and three top-level virtual server edges for `destination`,
`last-hop-pool` and `pool`. The public test preserves the separate `pool`
entry in `source-address-translation` and its target order. API protection
and APM OAuth keep their historical `create` entries. The compiled table
reproduced all 668 original rows byte for byte, with 239 generated and
429 historical. Formatting, targeted strict Clippy and all 55 workspace
gates passed on top of the `7ffcaa5d60` tooling refresh. The report WASM
rebuilt at 25,530,112 bytes and passed the pinned
byte check and blob URL query smoke test.

The generator derives pool member targets, CM traffic-group device order,
auth user partition access and WAM application policy from their authored
property descriptors. All four target kinds are registered. Five remaining
exact historical projections point to monitor `none` placeholders absent
from the object registry. The LTM pool's two monitor descriptors also need
explicit section selection. Those rows remain in the historical table.
The compiled table reproduced all 668 original rows byte for byte. It now
contains 243 generated rows. All 87 BIG-IP integration tests, 12 query
tests and 43 schema tests passed.
The report WASM rebuilt at 25,535,697 bytes, passed its pinned byte check
and queried a pool under a blob URL. The tracked-size check passed.

The four top-level virtual server list edges now come from the authored
graph annotations for `persist`, `policies`, `rules` and `vlans`. The
metadata `persist` edge follows the top-level edge, and both keep the 11
persistence targets in historical order. The standalone comparison
reproduced all 668 original rows and their first-match lookups. The four
rows bring the generated table to 247 edges. All 15 schema object query
tests passed, and the compiled table matched all 668 original rows byte
for byte. The report WASM rebuilt at 25,540,425 bytes, passed its pinned
byte check and queried a BIG-IP pool under a blob URL.

The event properties and profile relationships are authored facts. Preserve
their provenance when auditing individual rows, and validate relationships
through the public registry behavior. `cargo xtask gen-irule-event-categories --check` compares the
compatibility table with the rendering of 158 ordered rows from the first
public commit of #796. The appliance release remains unverified. Item 443
owns versioned event categories. The fixture reproduced the table body byte
for byte. The generator detected a valid but stale row and rejected a
duplicate event without changing its output. All three public registry
event-facts tests and all 53 workspace gates passed.

The report query-engine build uses pinned Rust, WASI SDK, wasm-bindgen and
Binaryen. The checked-in module passed a local byte comparison after the
build, a growable externref check and a Node smoke test that initialized the
report under a blob URL and queried a BIG-IP pool. The CI drift leg runs
`bash rust/bigip-query-wasm/build-wasm.sh --check` with the same pins. The new
25,368,400-byte module has an exact tracked-size allowance because the Rust
and Python report renderers directly embed it. The previous binary was
7,311,712 bytes. It carried 4.25 MB of code, compared with 19.97 MB in the
regenerated module.
After the flat-list graph change, the module is 25,399,208 bytes. A second
build matched both shipped assets byte for byte, and the blob URL smoke
test queried a BIG-IP pool.
