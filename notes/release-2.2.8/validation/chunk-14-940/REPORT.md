# Chunk 14 validation: #940 / C247 (PR #3119, merge `1d668a114c`)

Validator run 2026-12-17/18. Nothing was committed, pushed, commented or filed. Product code untouched. `/home/user/rc` untouched.

## Verdict: PARTIAL

The merge does what chunk 14 says on the reporter's shape, and I found no regression in what it newly *reports*. Across 517 new fixtures x 5 dialects, the fix is purely subtractive and only for S100: 0 new diagnostics of any code, 0 changes to S101/S102 or to any non-S10x diagnostic (0 of 2585 cells). Part 1 replays exactly (25/25 clean cells, controls unchanged, CLI and settled LSP agree).

It is PARTIAL rather than PASS for three reasons:

1. **New with #3119 (small, info level):** it silences S100 on `string length`/`string map` of a conditionally filled accumulator after the loop. The base warning was misplaced (on the `{}` initialiser) but it was the only signal; the unconditional twin still reports at the string op. See N1.
2. **Exposed, same family, unchanged:** the same "empty/initial literal treated as a different type" false positive still fires for non-empty literal initialisers (`{a b}`, `{x}`, `{0}`, `abc`, `"a b"`), for a copy of an empty variable, for `dict lappend`/`dict set` accumulators (S102), for a second loop on the same accumulator (S102) and a few other shapes. 72 of 431 fixtures I expected clear still warn on fixed (194 warned on base). See E1-E6. The steward's brief listed "a non-empty list" initialiser as a should-clear case: `[list a b]` is clear, a braced `{a b}` literal is not.
3. Several genuine-shimmer shapes are not detected on either binary (Older, O1-O3), so "must still warn" is only partly testable.

## Binaries

Both built from clean worktrees of `/home/user/tcl-lsp` (debug, `agent-build-env.sh`, `.deps` copied from `/home/user/rc/rust/.deps`). Disk was short, so base was built incrementally in the fixed worktree after checking out its commit (one `CARGO_TARGET_DIR` reused, binaries copied out). The build output is gone; the binaries are kept under the scratchpad.

| Role | Commit | `tcl --version` | Files | mtime (UTC) |
| --- | --- | --- | --- | --- |
| fixed | `1d668a114c0f5eab3c70e5ad08ff238bb9083d93` | `tcl 2.2.7-691+g1d668a11` | `/tmp/claude-0/s/252694261972/scratchpad/v940/bin/tcl-fixed`, `tcl-lsp-server-fixed` | 2026-12-17 22:08:10 |
| base | `504254ba69fc09b5c3b4aca4edbcb1f2ec3ff791` (`1d668a114c^1`) | `tcl 2.2.7-687+g504254ba` | `.../bin/tcl-base`, `tcl-lsp-server-base` | 2026-12-17 22:09:39 |

Diff between them: 3 files (`rust/tcl-compiler/src/shimmer/phi.rs`, `.../analyser/diagnostics/release_diagnostic_reports.rs`, the S100 KCS page). Pinned tclsh: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (`~/.local/bin`).

Position conventions: CLI = `tcl diag --json`, **1-based** `line1:col1`. LSP = settled `publishDiagnostics` via `tcl_probe.py lsp diagnostics --settle --language-id tclX.Y`, **0-based** `line0:col0`. CLI and LSP agreed on every compared fixture (LSP = CLI - 1 on both axes, 0 mismatches).

S100 fires on a committed type read as another (and at a control-flow join of two types); S101 is the same inside a loop; S102 is oscillation across loop iterations (KCS pages `docs/kcs/codes/kcs-diagnostic-s10[012]-*.md`). KCS S100 also says a pure literal's first read is free, which is the fix's basis for `{}`.

## Part 1: replay of chunk 14's receipts

Inputs: `/home/user/audit/notes/release-2.2.8/940/cases/` and `.../merged-1d668a11/cases/` (copied to `part1-cases/` here). All 13 cases run ok under tclsh 8.4, 8.5, 8.6, 9.0 and 9.1. Raw: `results/part1_cli.json`, `results/lsp.jsonl`.

| Case | CLI base, all 5 dialects (1-based) | CLI fixed, all 5 dialects (1-based) | LSP fixed, tcl8.6 and tcl9.0 (0-based) | Match to claim |
| --- | --- | --- | --- | --- |
| a original braced `foreach` font list | clear | clear | 0 diagnostics | yes |
| b explicit `list` control | clear | clear | 0 | yes |
| c unconditional accumulator | clear | clear | 0 | yes |
| d reporter's conditional accumulator | S100 1:1 (`ys`), S100 2:1 (`pts`) | clear | 0 (base S100 0:0 and 1:0) | yes |
| m proc form of d | S100 2:5 | clear | 0 (base S100 1:4) | yes |
| h conditional `lappend`, no loop | clear | clear | 0 | yes |
| e S101 control | S101 1:44 | S101 1:44 | S101 0:43 | unchanged |
| f S100 control | S100 2:14 | S100 2:14 | S100 1:13 | unchanged |
| g S102 control | S102 1:63 | S102 1:63 | S102 0:62 | unchanged |
| i int then list at loop exit | S100 1:1 | S100 1:1 | S100 0:0 | unchanged |
| j real oscillation | S100 1:1, S101 5:9 x2, S102 5:9 | identical | S100 0:0, S101 4:8 x2, S102 4:8 | unchanged |
| k int/list in proc | S100 2:5 | S100 2:5 | S100 1:4 | unchanged |
| l real oscillation in proc | S100 2:5, S101 4:18 x2, S102 4:18 | identical | S100 1:4, S101 3:17 x2, S102 3:17 | unchanged |

Clean cells: a, c, d, h, m x 5 CLI dialects = **25/25 clean on fixed** (confirmed). Controls e-l: identical diagnostics on base and fixed on every dialect. (j and l show the `S101` twice at one position; that duplication is on base too, see O4.)

## Part 2: adversarial fixtures

517 fixtures in `fixtures/` (generator `scripts/gen.py`; `fixtures/manifest.json` has id/category/expectation). Counts per category: A 156, B 28, C 45, D 40, E 38, F 74, G 76, H 45, X 15. Categories: A init x op x condition x loop matrix (156: lappend/linsert/concat/lset/dict lappend), B loop kinds (foreach/while/for/nested 2-4/foreach-multi) top-level vs proc, C post-loop uses, D multiple accumulators and reassignment, E genuine shimmers, F phi corner cases (empty body, one-arm definition, unset, upvar/global/namespace variable, passed to proc, deep nesting up to 14, long chains, many accumulators), G initialiser family and unconditional/dict twins, H misc bindings, X robustness. Run on fixed and base x 5 dialects (CLI, 5170 runs) and on tcl8.6 and tcl9.0 for a subset (LSP).

**tclsh:** 465/517 run ok on all five pinned versions. The other 52 fail only through version limits (45 fail on 8.4 only: `dict`, `lassign`, `{*}`, `ni`, `lreverse`, `return -level`, `apply`; 3 on 8.4 and 8.5: `try`, `oo::class`), plus 4 deliberate syntax-error robustness fixtures (X-003 to X-006). Shimmers are never errors, so "expected" is by the diagnostics' own definition (KCS S100/S101/S102), not by tclsh. Raw: `results/tclsh.json`.

**Expectation key:** `clear` = no S10x diagnostic expected (accumulator whose every read is a list op; first read of a literal is free); `warn` = a genuine conversion that S100/S101/S102 is defined to flag; `judg` = I could not decide from the definition (string op after the loop, empty-or-int, robustness).

### Totals (S100 / S101 / S102 diagnostic counts, whole fixture set)

| Binary | Dialect | S100 | S101 | S102 | fixtures with any |
| --- | --- | --- | --- | --- | --- |
| base | tcl8.4 | 237 | 66 | 78 | 245 |
| base | tcl8.5 | 243 | 69 | 95 | 253 |
| base | tcl8.6 / 9.0 / 9.1 | 244 | 69 | 95 | 254 |
| fixed | tcl8.4 | 84 | 66 | 78 | 105 |
| fixed | tcl8.5 | 82 | 69 | 95 | 114 |
| fixed | tcl8.6 / 9.0 / 9.1 | 82 | 69 | 95 | 114 |

(8.4 differs only on fixtures using commands 8.4 lacks, e.g. `dict`. 8.5/8.6/9.0/9.1 are identical to each other.)

Fixture level, CLI tcl8.6 (`results/score_fixture_level.txt`):

| Expectation | fixtures | warn on base | warn on fixed |
| --- | --- | --- | --- |
| clear | 431 | 194 | 72 |
| warn | 51 | 42 | 40 |
| judg | 35 | 18 | 2 |

Base -> fixed verdicts (517 fixtures, any dialect; `results/fixtures.tsv`): **unchanged 365, improvement 136, neutral 11, regression 5**. Every change is a lost S100 (160 lost on tcl8.6, 0 gained). The 5 "regression" are N1 (C-031, C-032, C-033, C-034, E-029). The 11 neutral are lost S100s on `judg`/`warn` fixtures where the lost message was the misplaced join warning and there is no unconditional twin signal (C-035..C-040 strmatch/regexp/toupper, F-043, F-062, H-012, H-013, H-016): none of the unconditional twins of C-035..C-040 warn either.

Genuine-shimmer fixtures that still warn on fixed (E, F `warn`): all of the kcs S102/S100 examples, string-then-list, int-then-list, append arms, `string length` right after unconditional `lappend`, oscillation across for/while/nested/proc, and deep (3-level) variants with a genuine string arm: 40 of 51. The fix did not mask any in-loop genuine shimmer: every `warn` fixture that warned on base for an in-loop reason (S101/S102) still warns identically.

### Timing

No crashes. Hangs: none. Slow files (debug build, machine load 35-60 from other jobs, so wall times are inflated; CPU time in `results/timing.txt`): base and fixed are within noise on every file, so the slowness is not from #3119. See O5 (analyser is super-linear in straight-line `if` chains). In the batch, no file differed in outcome. Individually timed above 5 s on both binaries: `F-052` (300 ifs in loop) 7-8 s, `F-056` (150 accumulators) 6-7 s, `X-012` (accs-400) 20 s, `X-014` (chain-150 if/else phi) 7 s, 800 sequential ifs 20 s CPU, 1000 ifs in a loop 40 s CPU, 2000 sequential ifs > 100 s (killed at 100 s on both).

### LSP (settled, tcl8.6 and tcl9.0)

29 fixtures/cases x 2 languages x 2 binaries (more, from an earlier larger subset, are also in `results/lsp.jsonl`). 0 failed. Settled diagnostics equal the CLI's after the 0/1-based shift. Changes base -> fixed are the same S100 removals as the CLI (e.g. d: base S100 0:0 and 1:0 -> none; C-031 base S100 0:0 -> none; D-022 base S100 0:0 x2, S102 5:17 -> only S102 5:17). No new LSP diagnostics. `results/lsp_analysis.txt`.

## Problems

### New with #3119 (clean/warned correctly on base, wrong on fixed)

**N1. A string op on a conditionally-filled accumulator after the loop no longer warns at all (info-level S100 lost).**

```tcl
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {
        lappend ys $i
    }
}
puts [string length $ys]
```

- base, tcl8.4-9.1 CLI: `S100 info 1:1 'ys' merges string and list at control-flow join` (1-based); LSP tcl8.6/9.0 `S100 0:0` (0-based).
- fixed: no diagnostic on any dialect, CLI and LSP.
- tclsh 8.6 and 9.0: prints `5`, rc 0.
- Unconditional twin (`C-041`: same program without the `if`) reports on both binaries `S100 5:21 variable 'ys' has list intrep but 'string' expects string (argument 2)` (LSP `4:20`). So the same read is flagged for the unconditional form and now silent for the conditional form. The base message was on the initialiser (misplaced and phrased as the false-positive it was), so this is lost detection, not a lost correct diagnostic; severity info. Same for `string map` (C-033), proc forms (C-032, C-034) and E-029 (`string length` after the loop with a sibling `append`). `string match`, `regexp`, `string toupper` do not warn in the unconditional form either, so they are neutral.
- Hypothesis only (product code not read for this): the join is no longer a shimmered incoming, so the later `string` read is not reported on this path.

### Exposed (in the claimed area, unchanged by the fix)

All below are identical on base and fixed (or base had one more S100 and the S102 stays). tclsh runs each ok on 8.4(8.5 for dict)-9.1.

**E1. Non-empty literal initialiser, conditional `lappend` (50 fixtures: `ne` = `{a b}`, `{x}`, `{0}`, `abc`, `"a b"`, copy of `{}`, lappend/linsert/concat/lset).** G-014:

```tcl
set ys {a b}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
```

CLI, all dialects: `S100 info 1:1 'ys' merges string and list at control-flow join` and `S102 warning 3:18 'ys' oscillates between string and list across loop iterations (thunking)`. Same on base. tclsh prints `4`. The unconditional version (G-013) is clear. `[list a b]` as the initialiser is clear. Even without a loop (G-070: `set ys {a b}` then `if {[llength $argv]} {lappend ys c}`) S100 fires at 1:1 (LSP 0:0); the empty-`{}` form of that (h) is clear. This is the "pure literal is a free first conversion" rule that the S100 KCS page states and that the fix applies only to the empty string.

**E2. Copy of an empty variable.** G-050: `set e0 {}` / `set ys $e0` / foreach + conditional `lappend ys` -> S100 2:1 and S102 4:18 (LSP 1:0 and 3:17), same on base.

**E3. `dict lappend` / `dict set` accumulators initialised `{}` or `""` (12 fixtures).** A-137:

```tcl
set ys {}
set k 0
while {$k < 5} {
    incr k
    set i $k
    if {$i % 2} {
        dict lappend ys k $i
    }
}
puts [dict size $ys]
```

tcl8.5-9.1: `S102 7:9 'ys' oscillates between string and dict across loop iterations`, base identical. The `for`/`ifelse` form (A-138) lost its S100 1:1 on fixed (LSP S100 0:0 gone) and keeps S102 5:9 (LSP 4:8). tclsh 8.6/9.0 prints `1`.

**E4. A second loop on the same accumulator keeps S102.** D-022:

```tcl
set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
puts [llength $ys]
```

fixed: `S102 6:18` (LSP 5:17); base had that plus two S100 at 1:1. tclsh prints `6`. G-073 (three loops) the same.

**E5. Accumulator passed through another variable (swap / copy round trip).** F-034: `set ys {}; set ys2 {}`, loop with `lappend ys $i` / `lappend ys2 $i`, then `set tmp $ys; set ys $ys2; set ys2 $tmp` -> `S100 1:1` and `S100 2:1` (LSP 0:0, 1:0) on both binaries. F-035 (`set ys2 $ys; lappend ys2 ...; set ys $ys2`) S100 1:1.

**E6. Other shapes:** init in two `if` arms (`set ys {}` / `set ys [list x]`) then loop (H-005): S102 7:18 remains (the S100 2:5 is gone). `array set a {x {}}` + conditional `lappend a(x)` (H-008): S102 3:18. Reassigning a non-empty literal in the loop (D-012 `set ys {p q}`): S100 1:1 + S101 x3 4:18 + S102 4:18, unchanged.

### Older (not related to #3119, present on base)

- **O1. Conditional accumulator plus a string op in the loop is not flagged** (genuine per the brief). E-002: `set ys {}; foreach i {1 2 3} {if {$i % 2} {lappend ys $i}; puts [string length $ys]}`: no S10x on base or fixed, whereas the unconditional form (E-001) gives `S101 4:25`. Also E-003 (`string toupper`), E-004 (`string range`).
- **O2. `append` to a list variable outside a loop is not flagged** (E-007: `set ys [list a b]; append ys "x"; puts [llength $ys]`).
- **O3. The KCS S101 example does not fire** (E-023, from `docs/kcs/codes/kcs-diagnostic-s101-shimmer-inside-loop.md`): `set items [list 1 2 3]; foreach item $items {puts [expr {$item + 0}]; puts [lindex $item 0]}` gives no diagnostic on any dialect on either binary. Also silent: global/upvar accumulators with an `append` arm (F-066, F-067), `catch` with a string arm (F-074), string op in a 3-deep inner loop (F-065).
- **O4. Duplicate S101 at one position** (e.g. D-012, j and l: two or three identical `S101` on one position).
- **O5. Unrelated S101 on a foreach variable.** `foreach i {1 2 3} {if {$i % 2} {puts $i}}` followed by `while {[llength $argv]} {puts y}` -> `S101 warning 2:9 variable 'i' has numeric intrep used in integer-only expression (operand of '%')` on both binaries (D-032, F-026, F-027, F-029 hit it; without the trailing `while` it is clear). tclsh runs fine. This is a false positive independent of accumulators.
- **O6. Performance:** the analyser is super-linear in straight-line `if` chains even with no accumulator (`timing/chain-noloop-noacc-*`: 200 ifs 3.6 s CPU, 400 ifs 6.7 s, 800 ifs 18.4 s on a debug build; 2000 ifs > 100 s). Same on base and fixed.

## Corpus differential

CLI `tcl diag --json`, fixed vs base, S100/S101/S102 only (1-based positions). Third-party sources are listed, not copied (`results/corpus_files.txt`, under `/home/user/tcl-lsp/tmp/`). **Scope is a filtered sample, not the full trees:** a debug build took 10-140 s per file on a loaded machine, so I ran only the #940-shaped files: `.tcl` under 40 KB that contain both an empty-literal initialiser (`set x {}` or `set x ""`) and `lappend`, smallest first. That gives 108 files: Tcl library 9.1.0 (12), 9.0.5 (11), 8.6.18 (8), 8.5.19 (9), 8.4.20 (10), Tk 8.6.18 library (18), and the 40 smallest such files of tcllib 2.0. Tk 8.4/8.5 and the rest of tcllib were not run. Dialect per set: tcl9.1, tcl9.0, tcl8.6, tcl8.5, tcl8.4, tcl8.6 (Tk), tcl8.6 (tcllib).

| Set | files | base S100/S101/S102 | fixed S100/S101/S102 |
| --- | --- | --- | --- |
| tcl 9.1.0 library | 12 | 0/2/2 | 0/2/2 |
| tcl 9.0.5 library | 11 | 1/2/2 | 0/2/2 |
| tcl 8.6.18 library | 8 | 1/0/0 | 0/0/0 |
| tcl 8.5.19 library | 9 | 1/0/0 | 0/0/0 |
| tcl 8.4.20 library | 10 | 5/0/1 | 2/0/1 |
| tk 8.6.18 library | 18 | 0/0/0 | 0/0/0 |
| tcllib 2.0 (40 smallest matching) | 40 | 3/7/2 | 1/7/2 |

**New in fixed: 0. Lost: 8, all S100, no S101/S102 change.** Checked by hand (source read):

| Lost S100 | Source | Verdict |
| --- | --- | --- |
| `tcllib-2.0/modules/virtchannel_core/core.tcl` 47:2 and `transformcore.tcl` 44:2 `'supported' merges string and list` | `set supported {}`; `foreach m {...} {if {$m in $methods} {lappend supported $m}}`; `return $supported` | exactly the #940 shape: correct removal (improvement) |
| `tcl8.4.20/library/package.tcl` 817:5, 818:5, 840:2 (`cmdList`, `lazyFileList`) | `set cmdList {}`/`set lazyFileList {}`, conditional `lappend` in nested `foreach`, then `llength`, `lappend`, `join` | #940 shape: correct removal |
| `tcl{8.5.19,8.6.18}/library/opt/optparse.tcl` 777:21 and `tcl9.0.5/.../optparse.tcl` 769:7 `'def' merges string and boolean` | `set def ""` in one arm, `set def false` / `set def $arg1` in others, only passed to `OptNewInst` | the empty literal `""` was the cause; no conversion is read: correct removal |

Kept on fixed (checked): `tcl8.4.20/library/ldAout.tcl` 211:2, 212:2 (`set ldCommand "ar cr $outputFile"` in one arm, `lappend ldCommand` in the other: a real interpolated string joined with a list), and `tcllib-2.0/modules/math/liststat.tcl` 59:28 (unrelated `expr` shimmer). No corpus change looks wrong.


## Evidence (all under `/home/user/audit/notes/release-2.2.8/validation/chunk-14-940/`)

- `fixtures/` 517 fixtures + `manifest.json`; `part1-cases/` copies of the 13 Part 1 cases; `timing/` scaling fixtures.
- `scripts/`: `gen.py`, `gen_timing.py`, `run_cli.py`, `run_tclsh.py`, `run_lsp.py`, `run_corpus.py`, `corpus_loop.sh`, `analyse*.py`, `classify.py`, `tabulate.py`, `time_individual.py`.
- `results/`: `cli.json` (raw per binary x dialect), `table.json`, `analysis.txt`, `classify.txt`, `fixtures.tsv` (per fixture expectation, tclsh status, base/fixed 8.6 result, dialects changed, verdict), `tclsh.json`, `part1_cli.json`, `part1_tclsh.json`, `lsp.jsonl`, `lsp_analysis.txt`, `corpus.jsonl`, `corpus_files.txt`, `timing.txt`, `score_fixture_level.txt`.
- Limitations: debug builds; the machine was heavily loaded and restarted twice, so timings are rough and the LSP/corpus runs were made resumable. LSP covers 29 of the 517 fixtures. No third-party corpus file was copied; paths are in `results/corpus_files.txt`.
