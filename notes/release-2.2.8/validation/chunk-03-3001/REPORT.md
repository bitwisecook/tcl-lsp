# Chunk 03 validation: #3001 / PR #3149 (optimiser and refactor frame effects)

Validator run, 2026-12-18. Nothing was built, committed, pushed or filed. All paths are under
`/home/user/audit/notes/release-2.2.8/validation/chunk-03-3001/`.

## Verdict: FAIL

Every claim chunk 03 made reproduces, and the refactor guard is a large improvement. But the C52 fix
introduces a **new wrong-code regression** that base `f8ff63d6` did not have. When the caller links `n`
through a command the optimiser cannot resolve statically (a dynamic command name, an ensemble, a TclOO
method), the fixed binary now folds `return $n` to a constant that is wrong. The original and the base
rewrite both print `2`. The fixed rewrite prints `1`. This hits 12 fixtures, 41 of 2,580 cells at the `full`
profile, on 8.4/8.5 for some and on 8.6–9.1 for most. See problem N1.

Two older gaps remain in the claimed area, unchanged by the PR: E1 (qualified relative write, base also
miscompiles) and E2 (`info level` inside an `apply`/`namespace eval` body is not refused by inline/extract).

## Binaries

| Role | Path | Version |
|---|---|---|
| fixed | `/home/user/rc/target/debug/tcl`, `tcl-lsp-server` | `tcl 2.2.7-790+g20e45ead` |
| base | `/home/user/rc4/target/debug/tcl`, `tcl-lsp-server` | `f8ff63d6` (lacks #3141 and #3149) |
| tclsh | `~/.local/bin/tclsh8.4` … `tclsh9.1` | pinned |

Caveats:
- Debug binaries on a heavily shared host (load average 40–115 during most of the run), so wall times are inflated.
- Opt runs were batched (about 40 fixtures per `tcl opt` call, split on an `FXMARK` line) because each call costs
  about 3.5 s of start-up. I checked that batching does not change the result, by comparing single-file
  and batch output on samples (e.g. `c_nsvar__plain` folds identically). Fixtures do not influence each other in a batch.

## Part 1: replay of chunk 03's receipts

The witness set is 56 scripts: 2262/g7, 2305/g7, 2415/g7 (including `repros/`) and 3001/fixtures (7); the list is `part1/files.txt`.
Note: `notes/2414` does not exist. The 3001 README and the issue comment name it, but the 49 scripts under
2262/2305/2415 plus the 7 fixtures make exactly 56, so I treat the "2414" reference as a doc error. Also,
`twice.tcl` exists twice (`2415/g7/twice.tcl` and `2415/g7/repros/twice.tcl`), so chunk 03's `replay.sh`
(which names output dirs by basename) overwrites one with the other. My replay keeps them apart.

| Receipt | Method | Result |
|---|---|---|
| 1,400 opt cells (56 scripts × 8.4–9.1 × readability/standard/full/aggressive/default), fixed | `scripts/run_p1.sh` + `compare.py` with `q` on stdin. Each script is prefixed with a marker line, so batches can be split. Compared stdout, stderr first line (line numbers normalised) and exit status | **1,400 / 1,400 match**. No stderr difference beyond line numbers, which is slightly better than chunk 03's 85 non-byte-identical cells, because the marker line shifts original and rewrite equally |
| Same 1,400 cells on base | same | 1,400 / 1,400 match (nothing was broken in base for these witnesses) |
| C38, C41, C51 "already fixed before" | witnesses match on base too | Confirmed: base and fixed rewrites are text-identical for 55 of 56 scripts across all 25 cells. Only `c52-ns` differs |
| C52 witness `3001/fixtures/c52-ns.tcl` | faithful `3001/replay.sh`, fixed and base, 25 cells each (`part1/faithful-*`) | 25/25 unchanged behaviour on both. Fixed folds `return $n` to `return 1` in 20 of 25 cells (every dialect at standard/full/aggressive/default; readability has no O100). Base never folds |
| C52 "folds on 8.4–9.1 under O100", prints 1 | `fx/c_nsvar__plain` and others | Confirmed on all five dialects, full and aggressive |
| Controls: caller links `n` via `variable`, `upvar #0`, `global`, `namespace upvar`, runtime-named `namespace upvar` must not fold | `fx/c_nsvar__{var,global,upv0,upv0ns,nsup,nsup_rt,eval_lnk,...}` | All refuse to fold and all match. Fold forms (command, `set r [..]`, `if {[..]}`) fold and match |
| C74: inline/extract refuse `info level` in brackets and joined `expr` | Part 2 refactor table | Confirmed for all the PR's forms (see below). `apply`/`namespace eval` bodies are an exception (E2) |
| `value_transfers_cli_opt` etc. | not re-run (no building) | not checked |

## Part 2: differential testing

### Opt differential

Original fixtures run on tclsh 8.4–9.1, optimised output run on the same tclsh. Compared stdout, stderr
(first line, `line N` normalised) and exit status. Fixtures catch their own errors, so stderr is normally empty
and results appear on stdout.

| Profile | Fixtures | Dialects | Cells per binary | fixed MISMATCH | base MISMATCH | Fixed-only | Base-only |
|---|---|---|---|---|---|---|---|
| full | 516 | 8.4, 8.5, 8.6, 9.0, 9.1 | 2,580 | **46** | 5 | **41** (12 fixtures) | 0 |
| aggressive | 275 (a subset of the 516) | 8.6, 9.1 | 550 | **26** | 2 | **24** (12 fixtures) | 0 |

Total: 3,130 cells per binary (6,260 optimised-vs-original comparisons). 41+24 = 65 fixed-only mismatch cells, all N1.
Both-binary mismatches are 5 + 2 cells, all E1. On 8.4/8.5 about 120/83 fixtures fail in the original for lack of
`apply`, `oo::`, `namespace upvar` or similar; those compare equal as errors and still count as matches.

Fixture families (`gen.py`, `gen_k.py`): 47 callee shapes × 14 caller shapes (`c_*`), 3 callees × 16 callers
(`e_*`), 42 caller shapes (`s_*`: lambda, TclOO method, top level, `namespace eval`, proc-in-proc), about 280 hand cases
(`h_*`: store elimination and sinking, caller-side links, `uplevel #0`/`namespace eval`/`apply` bodies in a proc,
TclOO implicit variables, frame-sensitive bodies `fs_*`), and 28 opaque-link cases (`k_*`).
The full generated set is 1,107 + 28 fixtures; the 516 that were run are listed in `core*.txt`; `extended.txt` is the rest, which was not
run for lack of time. The partial results under `results/opt` for some of those are from an aborted first pass and are not counted.

Fold differences, fixed vs base (`results/final-stats.json`):
- 248 cells at `full` have a different rewrite. 207 are benign (both binaries match tclsh, fixed folds more).
  41 are N1.
- Fixed gains O100 (`Fold return of constant variable`) in 201 cells and O114 in 5 cells (`h_st_sink10`,
  `h_st_sink7`), all correct. **Base-did-and-fixed-doesn't: 0.**
- O-codes seen on fixtures: O100, O101, O102, O108, O109, O112, O114, O129 at full; O126 at aggressive (same in both binaries, known #3134).

Mismatch list: `results/summary-full.json`, `results/summary-aggressive.json`, `results/cmp-*.json`
(raw per-cell `orig_out`/`opt_out`).

### Refactor checks (LSP code actions "Inline proc" and "Extract selection into proc")

`scripts/refactor.py` drives the server over JSON-RPC. Analyser dialect was the default (tcl8.6), and
behaviour was checked on tclsh 8.4–9.1. 59 frame-sensitive bodies and 20 safe bodies, each as inline and as extract, on both binaries
(158 cases per binary). When an edit was offered it was applied and original vs refactored run under tclsh.

| | fixed | base |
|---|---|---|
| Frame-sensitive, refused (inline / extract) | 52 / 53 of 59 | 19 / 13 of 59 |
| Frame-sensitive, offered and behaviour-changing | 3 (inline) + 2 (extract) | 31 + 35 |
| Safe procs offered (inline / extract) | 19 / 20 of 20 | 19 / 20 of 20 |
| Safe procs refused | 1 (`puts one; puts two`, multi-command body, same on base by design) | same |

So the C74 fix takes wrong edits from 66 to 5. Of the 5, two (`info script`) are an artefact of my harness
(the refactored file is saved under another name, so `info script` differs). The other 3 are E2. Several other
"allowed" frame-sensitive-looking bodies (`info exists x`, `info args f`, `namespace current`, `namespace which`) behave identically after
the edit in these fixtures, so no defect was seen. No lost capability on safe procs: identical to base.

### Corpus

258 tcllib/Tcl library files (100 from every 10th line of `corpus-files.txt`, plus 158 tcllib-only files from other
lines; 79 of the first 100 are tcllib, the rest are Tcl 8.6.18 library files), `tcl opt --dialect tcl8.6`, default profile, both binaries.
- **Exit status:** 258/258 rc 0 on both.
- **Output:** byte-identical for all 258. No file changed, so there was nothing to execute.
- **Timing and hangs:** no hang or timeout. Under load, 183 of the first 200 runs exceeded 5 s. Unloaded re-time (`results/retime-unloaded.txt`):
  `mime/mime.tcl` 45 s fixed / 42 s base, `snit/main1.tcl` 42 s / 56 s, `struct/graph1.tcl` 36 s / 38 s.
  Slowness is equal on both binaries (debug builds), not introduced by #3149. Fixed/base total time ratio 1.00.

### Known issues seen
- #3134 (O126): present in aggressive outputs on both binaries, no mismatch attributable to it.
- #3131, #3132, #3094: not seen.

## Problems

### New with #3149

**N1. Caller link made by an unresolved command is not seen; `return $n` folded to a wrong constant (wrong code).**
`linked_locals` scans only the caller body for scope aliases (and calls to resolvable procs). A call that cannot be resolved
statically (a command held in a variable, a TclOO method, an ensemble subcommand, a forward) can run `uplevel 1 {global n}`
and link the caller's `n`. The base treats every callee write of `n` as possibly reaching `n`, so it did not fold.
12 fixtures, 5 dialects (8.4 only for the dynamic-command case; the TclOO and ensemble ones need 8.5/8.6+); both full and aggressive.
Fixtures: `k_dyn_cmd`, `k_dyn_cmd_prefix`, `k_ens`, `k_ens_map`, `k_forward`, `k_oo_method`, `k_oo_method_late`, `k_oo_new2`, `k_oo_nsvar`,
`k_oo_nsupvar`, `k_oo_upvar_name`, `h_caller_callee_link_oo`. Code: O100.

Minimal repro `repro/p1_dynamic_link.tcl`:
```tcl
proc linkg {} {uplevel 1 {global n}}
proc ginc {} {global n; incr n}
set ::n 0
proc q {} {set c linkg; $c; set n 1; ginc; return $n}
puts [q]
```
- tclsh 8.6 and 9.1 on the original: `2`.
- fixed opt: `proc q {} {set c linkg; linkg; set n 1; ginc; return 1}`, **O100**, tclsh prints `1`.
- base opt: `return $n` unchanged, tclsh prints `2`.
- Note the optimiser resolved `$c` to `linkg` itself, yet still did not treat that call as a link.

`repro/p2_oo_method_link.tcl` (8.6+): `oo::class create C {method l {} {uplevel 1 {global n}}}; C create o`, caller `o l; set n 1; ginc; return $n`.
Original `2`, fixed opt `return 1` prints `1`, base `2`.

`repro/p3_ensemble_link.tcl` (8.5+): `namespace eval ens {proc l {} {uplevel 1 {global n}}; namespace export l; namespace ensemble create}`,
caller `ens l; set n 1; ginc; return $n`. Original `2`, fixed `1`, base `2`.

Direct proc calls that link (`linkg; set n 1; ...`), aliases, `eval`, `uplevel 0 linkg`, `apply`, `unknown` handlers and
`trace add execution` are all handled correctly (no mismatch). Chunk 03's controls only cover links written in the caller body.

### Exposed (claimed area, unchanged)

**E1. A relative qualified write in a proc is not matched with a callee's write (C38 area, "qualified writes"; present on base and fixed).**
```tcl
namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}
proc q {} {set ns::n 1; ns::inc; return $ns::n}
puts [q]
```
- tclsh (all five): `2`. fixed opt: `return 1`, prints `1`. base opt: also `return 1`, prints `1`.
- Fixture `h_qual_caller_write3`, all five dialects, O100. The absolute spelling `set ::ns::n 1` is handled correctly.
  Repro files: `repro/p4_relative_qualified.*`.

**E2. Inline/extract do not refuse `info level` inside an `apply` or `namespace eval` body (C74 "nested scripts").**
Allowed and behaviour-changing on both binaries (base also allows; fixed refuses the other 58 shapes):
```tcl
proc f {a} { puts [apply {{} {info level}}] }
proc g {} { f 1 }
g
```
Inline of `f 1` gives `puts [apply {{} {info level}}]` in `g`: tclsh 8.5–9.1 prints `3` before and `2` after
(same with `namespace eval ::ns {info level}`). Extract of `puts [apply {{} {info level}}]` out of `g`: `2` before, `3` after.
`namespace eval` is refused on extract, but not on inline. Files: `refactor/fixed/work/{inline_apply_lvl,inline_nseval_lvl,extract_apply_lvl}.tcl`
and the `*.after.tcl` next to them; results in `results/refactor-fixed.json`.

### Older (not touched by #3149)
None new beyond E1. `info script` after refactor differs only in my harness (file renamed), not a product bug.

## Files

- `scripts/`: `gen.py`, `gen_k.py` (fixtures), `run_opt.py`, `run_all.sh`, `run_p1.sh` (batched `tcl opt`), `compare.py`,
  `summarize.py`, `final_stats.py`, `refactor.py`, `corpus.py`.
- `fx/` fixtures; `core*.txt`, `agg.txt` (the lists that were run), `extended.txt` (not run).
- `results/opt/{fixed,base}/<profile>/tclX.Y/NAME.{tcl,codes}`: rewritten output and O-codes per fixture.
- `results/cmp-*.json`, `summary-*.json`, `final-stats.json`, `refactor-{fixed,base}.json` (`refactor-base.firstpass.json` has the 51 timeouts of the first pass, then retried), `corpus.json`, `corpus2.json`, `orig.json`.
- `part1/` (replay inputs, `faithful-*`), `p1` results under `results/p1`, `corpus/` (opt outputs), `refactor/` (edited sources), `repro/`.

## Process note

At about 04:07 host time I ran `pkill -f "rc/target/debug/tcl opt"` and `pkill -f "rc4/target/debug/tcl opt"` to stop my own first
batch. Those patterns also match any other validator's `tcl opt` runs using the same two binaries, so a concurrent chunk that was
running `tcl opt` at that moment (I saw one on iRules fixtures) may have lost a process. Later kills were by PID and checked
against the working directory. I did not touch `tcl diag`.
