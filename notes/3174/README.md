# #3174 (C337): Clay/Tool analysis cost since #3078

Owner: chunk 17. Product branch `claude/trusting-gates-nmmbuc`, [PR #3185](https://github.com/bitwisecook/tcl-lsp/pull/3185).

## Binaries

Debug builds, `CARGO_PROFILE_DEV_DEBUG=0`, each from its own worktree with `scripts/dev/agent-build-env.sh`:

| label | commit | note |
|---|---|---|
| base | `7dfa1a15` | parent of #3078 |
| rust | `4409034e` | `rust` at claim time; contains #3078 (`c3039519`) |
| fix | `28bde74d` (prod code), PR head `72c4f51f` | this change; the later commits only add tests, docs and formatting |

Host: 4 vCPU, 15 GB. Benchmarks were pinned with `taskset` to one CPU. A byte-identity sweep ran on two other CPUs at the same time (load average about 3). Runs are paired and alternate binary order each repetition.

## Phase 1: attribution

Stack sampling with gdb (`scripts/pmp.py`, `scripts/stages.py`; raw stacks are in `raw/prof-*.txt.gz`). `httpd.tcl`, `tcl diag --dialect tcl8.6`, rust minus base, about +7 s CPU:

| stage | base | rust | fix |
|---|---|---|---|
| `LineIndex::new` called through `full_word_span` (one whole-file `SourceMap` per word) | 0.4 s | 2.4 s | 0.3 s |
| walking definer bodies (`walk_method_body`, all included) | 0 | 4.7 s | 2.7 s |
| of which: module lowering for command trust (`whole_file_command_trust`), now including method bodies | 0 | 0.9 s | 1.0 s |
| `CompilationUnit::build_with` (new method units) | 1.7 s | 3.1 s | 3.1 s |
| CFG/SSA diagnostics | 1.3 s | 2.7 s | 2.7 s |

**Control.** Rewrite each `clay::define` in `httpd.tcl` as `oo::class create` (`sed -E 's/^(\s*)(::)?clay::define /\1oo::class create /'`). This plain-TclOO file costs the same on base as the Clay original costs on rust, on the CLI (9.82 s vs 10.13 s) and on the LSP (server CPU 31.2 s vs 31.0 s in a single run). #3078 therefore adds no Clay-specific per-class recomputation: it brings Clay bodies up to the cost the analyser already charges for TclOO bodies. The one disproportionate cost was the per-word line-index rebuild. It predates #3078, which multiplied it by walking every method body. The maintainer decided (Q17.1) that #3174 closes with that fix. The rest is tracked after 2.2.8: #2961 (the CLI analyses each file twice), #3179 (several LSP analyses per open), #3180 (registry surface admission, about 15%) and #3181 (TclOO/Clay per-method-unit cost).

## Fix

`tcl_lexer::word_span_in` / `word_closer_offset_in` compute `word_span` from the source alone, and `word_closer_offset` shares their body. `analyser::utils::full_word_span` calls `word_span_in`. For a frame based at offset 0 the answer is the same: the map contributed only `span.end() - 1`.

## CLI benchmark (`scripts/cli_bench.py`, `raw/cli-bench.json`)

CPU seconds (user+sys), median [min..max]:

| file | n | base | rust | fix |
|---|---|---|---|---|
| `httpd.tcl` (8.6) | 7 | 3.48 [3.42..3.76] | 10.13 [10.06..10.45] | 8.53 [8.27..9.39] |
| `httpd.tcl` as `oo::class create` (8.6) | 5 | 9.82 [9.74..10.13] | 10.31 [10.05..10.46] | 8.44 [8.21..8.98] |
| `practcl.tcl` (9.0) | 3 | 64.46 [63.46..65.95] | 96.31 [95.38..97.01] | 62.51 [62.27..64.87] |
| `tool.tcl` (8.6) | 5 | 13.56 [13.27..14.85] | 15.61 [15.19..18.98] | 16.19 [14.27..17.98] |
| `cat.tcl` (8.6) | 5 | 2.55 [2.51..2.65] | 2.60 [2.56..2.76] | 2.63 [2.61..3.10] |
| `json.tcl` (8.6, non-Clay control) | 5 | 4.04 [3.49..4.20] | 4.26 [3.84..4.37] | 3.88 [3.65..4.54] |
| Tcl 8.6.18 `init.tcl` (control) | 5 | 9.24 [8.77..10.42] | 10.23 [9.51..10.29] | 9.70 [9.01..10.07] |

Every run's stdout hash is the same for rust and fix. `tool.tcl` does not change: its overlapping ranges show no gain or loss.

## LSP benchmark (`scripts/lsp_bench.py`, `raw/lsp-bench-httpd.log`)

`httpd.tcl` with the `# tcl-dialect: tcl8.6` line from the #3078 validation. Fresh server per run, pinned to one CPU, n=3. Wall seconds, server CPU at idle:

| | base | rust | fix |
|---|---|---|---|
| first diagnostics | 2.22 [2.17..2.27] | 11.71 [11.70..11.80] | 9.74 [9.69..9.79] |
| `references` at `connect` right after first diagnostics | 0.63 | 9.42 [8.99..9.90] | 6.30 [6.30..6.39] |
| server CPU to settle | 5.54 [5.48..5.78] | 26.87 [26.33..26.92] | 22.84 [22.73..22.95] |
| `references` once settled | 0.01 | 0.11 | 0.11 |
| classes / methods in `documentSymbol` | 0 / 0 | 19 / 96 | 19 / 96 |

The validator's 5.5 s `references` was the request queued behind settle work. Settled, it takes 0.11 s.

## Byte identity and #3078's controls

- `tcl diag --json` exit status and stdout, rust vs fix (`scripts/ident.sh`, `raw/ident-result.txt`): 1,090 of 1,091 files are identical. The set is the 506 validation fixtures, `fixtures/p1*`, the validation corpus (Tcl/Tk 8.6 and 9.0 libraries) and all 69 Tcllib 2.0 `.tcl` files that mention `clay` or `tool`. `fumagic/filetypes.tcl` (1.3 MB) hits the 600 s timeout on both binaries and is not compared.
- LSP replay (`scripts/lsp_controls.py`, `raw/lsp-controls.log`): fresh server per file and binary, comparing `documentSymbol`, the published diagnostics, and definition plus references at every class and method symbol. Identical for all 43 `g7` shadow/replaced-definer fixtures, all 50 `g8` plain-TclOO fixtures, the 12 `r3` repros (replaced-top, replaced-in-ns-eval, local `proc define`, and the in-proc cases that are #3176) `httpd.tcl` (19 classes, 96 methods; `connect` has 1 definition and 3 references) and Practcl (45 classes, 254 methods; see below).

## Guards

- `tcl-lexer` `map_free_word_span_agrees_with_word_span_on_every_token`.
- `tcl-compiler` `analyser::utils::tests::full_word_span_cost_does_not_grow_with_the_document`: 20,000 spans in a 1 MiB document. Takes 0.01 s fixed. With the old body restored it takes 143.8 s and fails its 2 s bound.

## Gates and suites on PR head `72c4f51f`

`make rust-check` and `make prep-pr` pass. `cargo test -p tcl-lexer`: 732 passed, 0 failed. `cargo test -p tcl-compiler`: 10,812 passed, 0 failed. Codex review is clean on `72c4f51f`. CI is green apart from `cargo-deny`, which fails across the repository on RUSTSEC-2026-0691/0692/0693 (Wasmtime 51.0.1, Q07.5) and not because of this diff.

## Practcl

A single-server run, `scripts/lsp_one.py`, `practcl.tcl` with the tcl9.0 directive: first diagnostics 126.6 s on rust and 92.7 s on fix. `documentSymbol` gives 45 classes and 254 methods on both. The full comparison (`scripts/lsp_controls.py`, `raw/lsp-controls-practcl.log`) covers `documentSymbol`, the published diagnostics, and definition plus references at all 299 class and method symbols. It is identical on rust and fix.

## Post-merge replay

PR #3185 merged into `rust` as `5f2833b855e537b7b731caa0bee8540f604ac757`. A clean debug build from a fresh worktree of that commit (`tcl 0.1.0+g5f2833b8`) was compared with `rust` `4409034e` as "before". The runs are paired, alternate binary order and are pinned to one CPU each. They ran alongside the byte-identity sweep, so the load average was about 4 and absolute times are higher than in Phase 1.

CLI (`raw/cli-bench-merged.*`), CPU seconds, median [min..max]:

| file | n | before `4409034e` | after `5f2833b8` |
|---|---|---|---|
| `httpd.tcl` (8.6) | 5 | 11.20 [10.39..14.77] | 9.10 [8.80..10.68] |
| `httpd.tcl` as `oo::class create` (8.6) | 3 | 10.83 [10.80..10.98] | 8.78 [8.68..9.62] |
| `practcl.tcl` (9.0) | 3 | 116.68 [116.51..119.31] | 78.23 [75.87..79.97] |
| `tool.tcl` (8.6) | 3 | 16.36 [16.10..19.07] | 18.90 [16.30..19.41] |
| `tool.tcl` (8.6), rerun | 7 | 17.07 [16.13..18.07] | 16.05 [14.89..17.98] |
| `json.tcl` (8.6) | 3 | 4.05 [3.77..4.16] | 4.31 [4.09..4.80] |

Every stdout hash matches between before and after. The ranges for `tool.tcl` and `json.tcl` overlap. `tool.tcl` was rerun with n=7 because its first medians went the wrong way. Across both runs it shows no change, as in Phase 1.

LSP, `httpd.tcl` (`raw/lsp-bench-merged.log`), n=3, wall seconds:

| | before | after |
|---|---|---|
| first diagnostics | 13.07 [12.76..16.87] | 10.91 [10.35..11.25] |
| `references` at `connect` right after first diagnostics | 10.18 [9.61..11.00] | 7.41 [7.38..7.66] |
| server CPU to settle | 28.89 [28.37..34.64] | 24.96 [24.92..26.69] |
| `references` once settled | 0.12 | 0.12 |
| classes / methods | 19 / 96 | 19 / 96 |

`connect` has 1 definition (line 773) and 3 references (lines 773, 1011, 1014; 0-based). Both binaries give the same results in every run.

Byte identity (`scripts/ident_merged.sh`, `raw/ident-merged-result.txt`): 1,090 of 1,090 files are identical on `tcl diag --json` stdout and exit status. This is the Phase 1 set without `fumagic/filetypes.tcl`, which timed out on both binaries.

LSP controls (`raw/lsp-controls-merged.log`): the 106 files are identical. They are the g7 shadow/replaced-definer fixtures, the g8 plain-TclOO fixtures, the r3 repros and `httpd.tcl`.

## Stage shares for the follow-up issues

`scripts/followup_stages.py raw` writes `raw/followup-stages.txt`. It reads the same gdb samples as Phase 1. `fix1` is the production code that merged. The shares are posted on #2961 (two analyses in the CLI), #3179 (LSP entry points), #3180 (`authored_surface`) and #3181 (per-method-unit stages). With 79 to 247 samples per set, a share is good to about ±4 percentage points.

Practcl (`raw/lsp-controls-merged-practcl.log`): `documentSymbol`, the published diagnostics, and definition plus references at all 299 class and method symbols are identical. That is 45 class entries (the 13 from before #3078 plus the 32 `clay::define` classes) and 254 methods.
