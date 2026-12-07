<!--
tcl-lsp — a language server and toolchain for Tcl
Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
SPDX-License-Identifier: AGPL-3.0-or-later
-->

# Cross-version performance benchmark

A deterministic suite that drives a real `tcl-lsp-server` through a fixed
editing session against a pinned corpus of public Tcl projects, records
memory / CPU / wall time, and renders graphs for the release notes.

It exists to answer one question per release — *did this get worse?* — with
evidence rather than impression.

For the human-readable source, dialect, age/recency, licence, and coding-style
catalogue, see [`docs/CORPUS.md`](../../docs/CORPUS.md). The manifest below
remains the sole machine-readable source of benchmark pins.

## Quick start

```bash
cd scripts/perf
python3 fetch_corpus.py --scope small          # pinned clones into ./corpus
python3 get_server.py --tag v2.1.15            # binary into ./servers
python3 bench.py --server servers/v2.1.15/tcl-lsp-server --version 2.1.15 --scope small
python3 report.py                              # ./graphs/{memory,cpu,walltime}.svg + summary.md
```

**Cutting a release?** Do not run these by hand —
`scripts/release/perf_release.sh X.Y.Z` (or `make release-perf V=X.Y.Z`) does
the build, the corpus check, the benchmark, the manifest entry and the
re-render as one step, and refuses to silently overwrite a committed result.
See [the release process](#the-release-process) below.

Whole sweep:

```bash
python3 fetch_corpus.py --scope small
for tag in $(python3 get_server.py --all | awk '$2 != "UNAVAILABLE" {print $1}'); do
  python3 bench.py --server "servers/$tag/tcl-lsp-server" --version "${tag#v}" --scope small
done
python3 report.py
```

## The pieces

| file | role |
|---|---|
| `MANIFEST.toml` | Pinned corpus commits, benchmark scopes, anchor files, version list. The single source of truth. |
| `fetch_corpus.py` | Reconstitutes the corpus at its pins. `--verify-only` checks for drift without network. |
| `get_server.py` | Resolves a tag to a binary: published release asset first, else a build from the tag in a throwaway worktree. Cached. |
| `bench.py` | Runs the 15-check suite against one binary, samples RSS/CPU every 250 ms, writes `results/<version>.json`. |
| `report.py` | Turns `results/*.json` into three SVGs plus `summary.md`. Stdlib only, byte-for-byte deterministic. |
| `sweep.sh` | Benchmarks every version in the manifest, in order, on one machine and one harness revision. Use it rather than looping `bench.py` by hand, and re-run it whole whenever the check set changes. |
| `scan_budget.py` | One fresh server's cold workspace scan against CPU-second, peak-RSS and wall budgets; stops the server once a budget is certainly exceeded. `make scan-budget-tk` and `make scan-budget-tcllib` run it on Tk 9.0.4 and tcllib 2.0; the `scan-budget` PR job gates Tk. |
| `dialect_pair_bench.py` | One binary, one corpus, one fresh server per forced dialect (`--dialect jim --dialect tcl8.6`): time to first tokens, open → tokens and → diagnostics, edit → tokens, RSS. Not part of the release check set; see [spectcl-compiled-surface-plan.md](../../docs/design/registry/spectcl-compiled-surface-plan.md). |

`results/`, `graphs/` and `comparisons/` are committed — they are the record.
`corpus/`, `servers/`, `.stage/` and `.build/` are generated and ignored.

## The check set

Ordered, hard-coded, and an **interface**: reordering or redefining a check
invalidates comparison against stored results. Add checks at the end.

| # | id | what it measures |
|--:|---|---|
| 1 | `scan.workspace` | Cold cross-file index build |
| 2 | `open.docs` | Opening 4 documents + first analysis |
| 3 | `edit.storm` | 400 keystrokes, no requests — pure buffer/analysis churn |
| 4 | `edit.tokens` | 100 keystrokes each followed by `semanticTokens/full` |
| 5–9 | `nav.*` | hover, definition, references, completion, symbols+folding |
| 10 | `lens.resolve` | `codeLens` + `codeLens/resolve` (where reference counts are computed) |
| 11 | `action.codeaction` | Code actions at 12 positions, as an editor issues on cursor move |
| 12 | `refactor.rename` | Workspace symbol rename |
| 13 | `refactor.filerename` | External file rename: `willRenameFiles` → move → `didRenameFiles` → watched-file events |
| 14 | `nav.after_rename` | References again — a twin of #7, so state stranded by a rename shows as a gap between them |
| 15 | `close.docs` | Closing every document (closed-file retention) |

## What makes it deterministic, and what does not

Deterministic: the corpus (pinned commits, verified), the documents chosen
(sorted by relative path, then shuffled with a fixed seed), the positions
navigated (definition sites, in source order), the edits (fixed sequence of
constant-length inserts), the check list and its order, and every byte
`report.py` emits.

**Not** deterministic, and not fixable: wall time and CPU depend on the
machine. Run the whole sweep on one host, or the bar graph compares hardware
instead of releases. `summary.md` records the host it ran on for this reason.

### CI results are not a substitute for macOS results

Worse than a constant factor: the two platforms take **different code
paths**. Measured on the same corpus, same four documents, same 6 requests,
same 25 locations returned:

| check | Linux (CI) | macOS (arm64) |
|---|--:|--:|
| `nav.references` | 0.38 s / **0.0 CPU s** | 9.97 s / **9.9 CPU s** |
| `lens.resolve` | 0.21 s / 0.0 CPU s | 9.80 s / 9.8 CPU s |
| `nav.after_rename` | 0.15 s / 0.0 CPU s | 9.79 s / 9.8 CPU s |

Identical answers, ~10 CPU-seconds each on macOS and effectively none on
Linux. The #1297 blowup (`RunOrder::alternatives` losing its fast path) does
not trigger on the Linux runner. `nav.hover` differs in *result* too — 6
items on Linux, 0 on macOS — so this is not only a performance divergence.

Consequence: **the CI job cannot catch a #1297-class regression**, and the
release-notes graphs, if generated on a Linux runner, will not show the
behaviour macOS users get. Until that is understood, treat CI as a trend
line for the checks it does exercise, and run the sweep on macOS before
trusting a release figure. This is tracked on #1297.

Two design points worth knowing:

- **Typing-storm texts never repeat and never grow.** Each keystroke produces
  a fresh text of constant length, so nothing can hide behind an
  identical-input cache short circuit, and growth can never be blamed on a
  larger buffer. A version whose memory line keeps climbing to the right of
  this check has a leak; one that plateaus does not.
- **Anchor files.** `[anchors]` in the manifest lists paths that must always
  be opened, pinning known pathological shapes. Without one, a seeded
  selection that happens to land on four cheap files reports a clean run
  while the regression the suite exists to watch sits untouched. **Add an
  anchor whenever a performance issue is found.**
- **A check that issues zero requests fails.** A 0.000 s bar in a release-notes
  graph reading as "this got faster" is worse than no bar, so the suite
  refuses to record one.

## Reading the pre-2.1.14 results

Every version from **2.1.0 to 2.1.13 fails `scan.workspace`** with an
identical 120.0 s. That figure is *this harness's wait timing out*, not the
server's indexing time: `wait_for_workspace_scan` blocks on a
workspace-scan-complete signal that those releases do not emit. 2.1.14 is
the first version where it settles (1.8 s), and 2.1.15/2.1.16 do too
(0.4 s / 0.8 s).

Two consequences when reading the graphs:

* The 120 s `scan.workspace` bars for 2.1.0–2.1.13 are hatched (failed) and
  must not be read as "indexing took two minutes". They are a harness
  limitation against older servers.
* Those versions were still indexing while the rest of the suite ran, so
  their later checks measure a partially-populated index. The `items`
  column shows it plainly — `nav.references` returns **7** results on
  2.1.0–2.1.9, **13** on 2.1.10, and **25** from 2.1.11 onward, which is
  what the settled versions also return. A fast check against a smaller
  index is not a faster server.

So treat 2.1.0–2.1.9 as indicative only. From 2.1.11 the reference counts
agree with the modern versions, and from 2.1.14 the scan settles too, which
is where the numbers become straightforwardly comparable.

## Corpus scopes

`python3 fetch_corpus.py --list` prints the groups and scopes; the manifest is
the source of truth.

`small` (georgtree, ~113 files) is the default and the right one for routine
release tracking: seconds to run, and it still contains `SpiceGenTcl`, the
smallest corpus member that builds a `source` forest and package edges at
once — the shape behind #1297. `medium` and `full` (~2400 files) exist for
scan-cost and steady-state memory work.

`irules` (14 repos, 217 source files) is the iRules corpus. It is **not** a
benchmark scope — the check suite's anchors and seeded document selection are
tuned for the Tcl corpus — but it is the right one for dialect work:
diagnostics, the command registry, `when` blocks. `everything` is both
dialects, for sweeps that want maximum surface (fuzzing, parser crash hunts,
false-positive audits) rather than comparable timings.

Two things to know before sweeping the iRules tree:

- **iRule sources are often not `.tcl`.** Across these repos it is roughly 147
  `.tcl`, 63 `.irule`, 7 `.tmsh` and 198 `.txt` — DevCentral publishes iRules
  as plain text. Globbing `*.tcl` silently drops most of the corpus, so
  `fetch_corpus.py` counts `.tcl`/`.irule`/`.tmsh` and reports which suffixes
  it counted.
- **The iRules groups are outside every existing benchmark scope, on
  purpose.** Stored results only compare within one `corpus.revision`, so
  adding files to `small`/`medium`/`full` would invalidate every measurement
  taken so far. No existing pin moved when they were added, so
  `corpus.revision` did not change either.

`everything-private` additionally pulls `bitwisecook/tcl-lsp-testsrc` (~620
publicly-sourced iRules gathered from 60+ upstream repos). That repo is
private, so the entry needs `--include-private` and credentials; without them
the fetcher prints a `skipped` line rather than failing, because a private
entry quietly dropped from a corpus is indistinguishable from one that was
never there.

## Growing the corpus

Add a `[[repo]]` block with an exact `commit` and put its `group` in a scope.
Pin to a SHA, never a branch — the whole point is that a run a year from now
measures the same bytes. Advancing an *existing* pin is a different act: it
invalidates every stored benchmark result, so bump `corpus.revision`, re-run
the sweep, and say so in the release notes.

## Version coverage

Native `tcl-lsp-server` release assets start at **v2.1.5**. v2.1.0–v2.1.4
have no asset and are built from their tags, which is slow on first run and
cached after. v2.1.2 was never released. `get_server.py --all` prints
`UNAVAILABLE` for anything it cannot produce rather than silently skipping.

Prefer the published asset over a local rebuild where one exists: it is the
binary users actually ran, and a rebuild can differ in toolchain and flags.

## Reading the graphs

**One release is blue; every other one is grey.** The release being cut is
drawn in a saturated blue, at more than double the stroke width, and painted
last so nothing can cover it. Every earlier release is on a neutral ramp that
fades with age — palest is oldest, and the bars in a wall-time group therefore
run left-to-right from the first release to this one. Four signals carry the
distinction at once (hue, lightness, stroke weight, z-order), so it survives a
greyscale printout and every form of colour-vision deficiency.

`report.py` highlights the newest result by default. `--highlight VERSION`
names a different one — and errors rather than falling back if that version has
no result, because a graph captioned "here is 2.1.20" that is actually
highlighting 2.1.19 looks entirely correct. `--no-highlight` returns to the flat
Okabe-Ito categorical palette, which is the right choice for the other job these
graphs do: comparing two arbitrary versions where neither is *the* subject.

- `memory.svg` — RSS against elapsed time, one line per version. A line that
  climbs and never flattens is the leak shape. Lines end at different x
  values because slower versions take longer to complete the same suite.
- `cpu.svg` — CPU utilisation, differentiated from cumulative CPU seconds.
  Can exceed 100%: the server is multi-threaded.
- `walltime.svg` — grouped bars, log10 Y by default because checks span
  0.001 s to 30 s and a linear axis makes the fast ones invisible. Hatched,
  dashed bars are checks that failed or timed out; their height is the
  timeout budget, not a measurement.
- `summary.md` — the table, with the highlighted release's row in bold, plus a
  release-over-release delta. That delta is only printed when both runs were
  measured on the same host; across the macOS→CI boundary it would be a claim
  about hardware dressed up as a claim about the release, so the fragment says
  so instead of quoting a number.

## The release process

The graphs are release-notes artefacts, so producing them is part of cutting a
release rather than something to remember afterwards.
`scripts/release/rust_release.sh` drives the whole sequence; each step is
idempotent and separately runnable:

```bash
scripts/release/rust_release.sh next patch      # -> X.Y.Z
scripts/release/rust_release.sh prepare X.Y.Z   # preflight, bench, graphs, notes, verify, commit
#   ...open + merge the notes PR against `rust`, then pull and:
scripts/release/rust_release.sh tag X.Y.Z
```

`prepare` builds the server from the tree about to be tagged, benchmarks it into
`results/X.Y.Z.json`, adds `vX.Y.Z` to `MANIFEST.toml`, re-renders `graphs/`
with X.Y.Z highlighted, and writes the performance section of
`RELEASE_NOTES.md` — including the four release-asset URLs that are the easiest
thing in the whole release to leave pointing at the previous version.

`verify` (also `make release-verify V=X.Y.Z`) is the gate: it re-renders the
graphs into a scratch directory and diffs them against the committed ones, so a
`graphs/` that no longer matches `results/` cannot reach a tag. `tag` re-runs it
before handing off to `tag.sh`.

The committed result is the release record and is measured wherever the
maintainer chose to run it. `.github/workflows/perf.yml` measures the tag again
on its own runner for the trend line, but when a committed result already exists
for that version the committed one is what gets rendered and attached to the
GitHub Release — see the CI-vs-macOS warning above for why that ordering is
deliberate.

## Interpreter instruction counts

`interp_instructions.py` measures the two script engines, the bytecode VM
(`tclvm`) and the runtime (`runtime/rust`), rather than the language server. Each
benchmark in `interp/` runs at two iteration counts under callgrind, and the
difference in total instructions per extra iteration is the cost of one
iteration, free of startup. Counts are deterministic for one binary on one
machine, so the `interp-instructions` job in `perf.yml` builds the pull request's
base and head on the same runner and fails when any benchmark grows by more than
2%.

```bash
scripts/perf/build_interp_engines.sh . /tmp/head      # needs tmp/tcl9.0.4/libtommath
python3 scripts/perf/interp_instructions.py measure \
    --engine tclvm=/tmp/head/tclvm --engine runtime=/tmp/head/runtime --out head.json
python3 scripts/perf/interp_instructions.py compare base.json head.json
```

A benchmark is a Tcl script with an `@N@` iteration placeholder. Hash maps on
the compile path must use a deterministic hasher: a per-process random seed
makes startup cost vary between the two runs and swamps the per-iteration
difference.

## Crate-split baseline (106a)

`split_baseline.py` records the release-build Now-1 baseline on a benchmark
runner. Dispatch `perf.yml` with mode `split-baseline` and optionally
`candidate_sha` pinned to the revision to measure. This job enforces no latency
or size budget and does not run on pull requests. It builds the server and VM
in the existing `release` profile and verifies the fixed Tcllib 2.0 source.

The editor-action workspaces are deterministic: a six-line file, a 10,000-line
file with real procedure definitions and calls, and a two-file `source`
workspace. Each records startup time/RSS, cold scan, warm definition p95,
references, formatting, edit-to-definition latency and restart scan. The
post-edit clock includes readiness of the current version's diagnostics;
this is not a claim about a binding-only phase. Initial workspace readiness
is required, and provisional, missing and invalid answers are excluded from
percentiles with their counts and reasons retained.

The Tcllib row scans and analyses every `.tcl` module, acknowledging each
opened document's diagnostics. VM and optional runtime engine rows use the
shared `interp/` scripts at the recorded iteration count, with Tcl 9.0 and
`TCL_LIBRARY` unset; times include process startup. RSS is the whole server
process, normalised by the workspace's line count, not an allocator delta.

JSON and Markdown reports are checkpointed between workspaces and uploaded
as the `split-baseline-<run id>` artifact. Copy the measured summary and run
link into `docs/work/build-test-cost/current-state.md`; item 90's measurement
record and item 483 read that single baseline. A partial row is not a complete
performance result, and an empty sample set has no percentile.

Owner decision, 27 November 2026: keep this scripts/CI-only. Summary-only
timing and the 50-user-pack warm-load interface remain explicitly unavailable
until their owners expose them (483 and 416). Unbuilt WASM, VSIX, JetBrains,
web and WASI artefacts also remain unavailable; pass `--artefact KEY=PATH`
when a runner has built one from the measured revision. Never substitute a
size from another revision. No new Rust instrumentation or packaging pipeline
is part of this harness.

Local harness checks (no release build or performance claim):
`python3 -m pytest scripts/perf/test_split_baseline.py`.

Binding-only cold timing at 10,513 lines and on-disk binding reload remain
unavailable until item 103 exposes those tiers. Workspace cold/restart timings
include parsing and other analysis and are labelled separately.

Workspace scans have a separate `--scan-timeout` (600 seconds by default);
request and document readiness timeouts remain 120 seconds. Tcllib scans
share its 1,800-second end-to-end budget. An incomplete scan prevents editor
latency samples. The source fixture contains an unindented script body so
formatting produces a real edit instead of an already-formatted null result.

For a same-runner release comparison, dispatch `perf.yml` in
`split-baseline-paired` mode with full `baseline_sha` and `candidate_sha`
commit IDs. Both revisions use the same Rust toolchain and the dispatch
commit's harness. The `split_paired_case` input defaults to `all`. Select
`small`, `large`, `source`, `tcllib` or `engines` to measure a single case
on both revisions. The job fetches the shared verified Tcllib 2.0 source
for `all` and `tcllib`.

The `split-baseline-paired-<run id>-<attempt>` artifact retains both sides'
checkpoints, logs and exit statuses, plus `comparison.json` when both
measurement artifacts exist. A selected case other than `all` is appended
to that artifact's name and recorded in its workload ID. The process caps
are 45 minutes per build and 65 minutes per all-case measurement, or
40 minutes per selected-case measurement.

To compare two release builds, run both measurements in a single runner job
from the same harness checkout and fixed corpus. Generate one fresh pair ID
for that job and one workload ID identifying the harness and its corpus.
Supply identical case, dialect, corpus and benchmark settings to both
measurements, including the verified Tcllib source when measuring Tcllib.

```bash
python3 scripts/perf/split_baseline.py --server "$baseline_server" \
  --revision "$baseline_sha" --case source --pair-id "$pair_id" \
  --workload-id "$workload_id" --out "$baseline_out"
python3 scripts/perf/split_baseline.py --server "$candidate_server" \
  --revision "$candidate_sha" --case source --pair-id "$pair_id" \
  --workload-id "$workload_id" --out "$candidate_out"
python3 scripts/perf/split_baseline.py \
  --compare "$baseline_out/baseline.json" "$candidate_out/baseline.json" \
  --out "$comparison_out"
```

The comparison requires common pair and workload IDs, stable host fields
and identical configuration. It writes `comparison.json` with baseline and
candidate values and candidate-minus-baseline deltas in ms, KiB or bytes.
Relative deltas are percentages of the baseline and are null when that
value is zero. Timing rows require every requested sample and matching
result counts. Missing, rejected and partial rows are unavailable. The
comparison exercises no performance budget gate. Unpaired runs and
merged artifacts remain usable for diagnosis.

### In-process whole-file analyser repeat

Set `repeat_analyser` to `true` in `split-baseline-paired` mode to include
this probe, or set `split_paired_case` to `repeat-only` to run just the analyser
probe. When both workloads are selected,
each example build reuses its revision's release target. The example build
has a 25-minute cap and its measurement has a 10-minute cap.

The job compares and uploads the probe results as
`split-baseline-paired-repeat-<run id>-<attempt>` before it starts preparing
the general measurements. The artifact includes both raw TSVs, logs and
exit statuses. Its `repeat-comparison.json` reports the pinned corpus
identity and cold and repeat latency deltas. A diagnostic mismatch or
incomplete run leaves the deltas unavailable.

The 687-line repeat probe uses the pinned Overrides splice described in the
[caching design](../../docs/work/name-handling/caching-design.md#per-procedure-w210-spike).
Run it on the release benchmark runner with two clean disposable checkouts of
the exact commits. Start from the fixed harness checkout. Stage the probe on
both sides and build it with the same stable toolchain and release profile.

```bash
package=$(python3 scripts/perf/prepare_analyser_repeat.py \
  --checkout "$checkout" --revision "$revision" --fixture "$fixture")
timeout --kill-after=20s 45m cargo +stable build \
  --manifest-path "$checkout/Cargo.toml" --locked --release \
  -p "$package" --example analyser_repeat_probe --target-dir "$target"
timeout --kill-after=20s 10m \
  "$target/release/examples/analyser_repeat_probe" "$fixture" > "$samples"
```

Reuse the verified fixture on the same runner. Use separate checkout and target
directories for baseline and candidate. The preparation command stages the
example in the appropriate database integration package and leaves the locked
dependency graph unchanged.

Each binary runs one cold analysis followed by 20 fresh `Analyser` calls on the
same text in one process. It reports durations in nanoseconds and verifies that
every repeat returns the same nonempty public diagnostics as its cold call.
The timing excludes fixture loading and diagnostic validation. Keep both TSVs
and verify their diagnostic rows match before comparing cold and repeat times.
A nonzero exit or missing sample makes the probe incomplete. The editor-action
workflow measures its own LSP scenarios separately.
