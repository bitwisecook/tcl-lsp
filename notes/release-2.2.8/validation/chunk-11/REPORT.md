# Chunk 11 validation: #3026 / PR #3068 (C233, C236)

## Verdict: PARTIAL

The chunk's 96-comparison replay reproduces exactly. `array statistics` matches C Tcl on every release, including the exact text for empty, small and 2,000-element arrays and every error. The search members match on ids, reuse, wrong-array and unknown-id errors with errorCode, whole-array unset, `array unset`, upvar, global and namespace aliases, cross-proc use, empty arrays, concurrent searches and lifetimes. One in-scope divergence remains on every release, in both runtimes. In C, a failed element lookup invalidates every active search on that array, and the products keep those searches alive (M1). The other mismatches are out of scope, and pre-fix builds show they already existed.

## Binaries (merge `d457b2d05faf`, `/home/user/rc` clean, not rebuilt)

| binary | mtime (UTC) | sha256 |
|---|---|---|
| `/home/user/rc/target/debug/tclvm` | 2026-12-16 21:57:55 | `c05452c0…d2947c` |
| `/home/user/rc/target/debug/examples/run_script` | 2026-12-16 21:58:54 | `eb1d6e7d…1d771f5451` |
| `/home/user/rc/target/debug/tcl` | 2026-12-16 21:58:25 | not used for comparisons |

These checksums differ from `notes/3026/merged/products.sha256` because the chunk built in another worktree (`/workspace/tcl-lsp-worktrees/3026-merged`). The behaviour still reproduces byte for byte, as shown below.

References: `~/.local/bin/tclsh8.4/8.5/8.6/9.0/9.1` (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0). The chunk's other three releases (8.6.16, 9.0.4, 9.1b0) are not installed on this host. `replay.py` takes them from `core-8-6-16`, `core-9-0-4` and `core-9-1-b0` source builds. I built those three from the `tcltk/tcl` tags in scratch, and `info patchlevel` confirmed each one.

Pre-fix controls: first parent `d2c967d87e`, built in a scratch `--shared` clone. tclvm `9c4794a0…`, run_script `dbaa74b2…`.

## Counts

- **Chunk replay rerun** (`replay.py` from a scratch copy, 8 releases × 3 vectors × file/stdin): **96/96** match. The result JSON is identical to `merged/engine.json` (`replay-rerun.json`).
- **Own fixtures** (`fx/`, 23 files, 8 releases × file/stdin × 2 runtimes, 20 s timeout, no timeouts): **576/736**. TclVM 298/368, standalone 278/368. Fixtures 01–03, 05–09, 11–14, 18, 19 and 23 match everywhere.
- CLI: `tcl diag --json --show-suppressed` gives 0 diagnostics on both audit controls for tcl8.4–9.1. A misuse file gives E002/E003, so empty results are real. `--require-fresh` is not a `tcl diag` flag on this build. I did not rerun the LSP.

## Mismatches

| # | fixture(s) | runtimes / releases | minimal repro | C | products | in scope | pre-fix |
|---|---|---|---|---|---|---|---|
| M1 | 22, 04 (8.4 `incr`) | both, all 8 | `array set a {x 1}; set s [array startsearch a]; catch {set a(nope)}; array nextelement a $s` (also `info exists a(nope)`; 8.4 failed `incr a(new)`) | `couldn't find search "s-1-a"` (`TCL LOOKUP ARRAYSEARCH s-1-a` on 8.5+) | `x`: the search survives | **yes** (C233 invalidation) | new surface; searches were refused before |
| M2 | 10, 17 | both, all 8 | `array set a {k0 0 k1 1 k2 2 k3 3 k4 4 k5 5}; puts [array names a]` | `k5 k1 k2 k3 k4 k0` | `k0 k1 … k5` (insertion order). The search order does match C, so the search and `array names` orders disagree. | no (`array names`/`array get` ordering) | yes, same in pre-fix tclvm/standalone |
| M3 | 15 | both 8.4/8.5; standalone 8.5+ | `catch {array s a} m; puts $m; puts $errorCode` | 8.4/8.5: `ambiguous option "s": …` and `TCL LOOKUP INDEX option s` (8.5) | `unknown or ambiguous subcommand`; standalone errorCode `NONE` | no (ensemble dispatch) | yes |
| M4 | 15 | tclvm 9.0/9.1 | same as M3 | subcommand list includes `default` | `default` omitted | no (#2545 `array default`) | yes |
| M5 | 16 | both 9.0/9.1 (all four 9.x builds) | `proc tr args {puts $args}; array set d {x 1}; trace add variable d unset tr; eval {unset d(x)}` | `d x unset` | `d(x) x unset` | no (trace name1; #3013 family). No search is involved. | yes |
| M6 | 20, 21 | standalone, file entry | `error boom` as a script file | message plus `while executing …` errorInfo | `error: boom` | no (run_script front end) | yes |

The pre-fix repros are in `pre-fix/`. The pre-fix standalone build also reports `invalid command name "for"` on loop scripts, so I checked M2 on it with a loop-free script.

## Files

`run.py` (stdlib only: `python3 -I run.py [--rc] [--extra DIR]`), `results.json` (all rows, binaries, summary), `replay-rerun.json`, `fx/*.tcl`, `pre-fix/*.tcl`.

## Post-RC handoff review on 20 December

The #3026 release item remains verified complete. Exact #3068 head `ea519f550` and merge `d457b2d05` have the same tree. All eight required checks passed and both review threads were resolved. The independent 96-case replay and owner fresh CLI and settled LSP checks cover the scoped array behavior. The replay comment precedes closure. Earlier failed-lookup and array differences stay open in #3076 and #3077. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49899348159) · [Issue replay](https://github.com/bitwisecook/tcl-lsp/issues/3026#issuecomment-7786621017)

Archived baseline evidence on `fdeecbe76` covers 40 C95 and ten C122 rows. C172 matches command admission and private-command visibility on all five manifest pins. Tcl 8.4 and 8.5 wording differs between the native and product refusals. [C95/C122 baseline](../../../3008/chunk-11/baseline-replay.json) · [C172 baseline](../../../2545/chunk-11/baseline.json)

The paused-work handoff retains three open post-RC PRs and all scoped residuals. #3213 `af1726ba0` passed all eight checks and exact review. #3216 `1f10e4919` has clean exact review, CI in progress, 12 matching direct-frame controls and 238/244 strict broad comparisons. The other six are recorded standalone runner stderr differences with matching frame output and exit status. #3218 `cc02bb57b` has clean exact review, CI in progress and 56 matching scoped runtime comparisons. Keep C106 on #3008 and the storage, trace, promotion and scalar-write residuals on #2545. C241 still governs the arity dependency, and chunk 13 retains C25. Preserve both CLI fixture sets at the resync boundary and replay each clean merge. [Owner handoff and exact evidence](../../../3026/chunk-11-handoff.md)

The independent review accepts the post-RC handoff. Keep the current chunk owner as contact pending a successor assignment. No new build was needed for this evidence review.
