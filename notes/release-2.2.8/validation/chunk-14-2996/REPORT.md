# Chunk 14 validation: #2996 / PR #3133 (`f8ff63d6`), 2.2.8

Validator: independent, read-only on product code. Nothing committed, pushed or filed.

## Verdict: PASS (with caveats on claim wording)

* Chunk 14's receipts replay exactly: 40/40 `tcl opt`, 15/15 minify, the C136 diagnostics, and the 8.4 rename of `م`.
* Differential testing of 1029 fixtures x 5 dialects found **0 regressions** (nothing MATCH on base and MISMATCH on fixed) and **154 improved cells (66 fixtures)**.
* The only O-code whose use changed is O126, which fires 135 fewer times. Nothing else moved.
* The fix is narrow. The same textual-read class still has unfixed siblings in the optimiser, and `minify --compact` is unsafe on quoted-script reads. All of that is identical on base and fixed ("Exposed" and "Older" below). The claim "C23/C135 verified" holds only for the three #2667 witnesses.
* PR #3133 did not change #3134. The only relative-store cell that flipped is the `a:::b` store read as `a:::b` by a quoted script.

## Binaries

| | path | version | built (mtime UTC) |
|---|---|---|---|
| fixed | `/home/user/rc4/target/debug/tcl`, `tcl-lsp-server` | `2.2.7-773+gf8ff63d6` | 2026-12-18 01:59 |
| base  | `/home/user/rc3/target/debug/tcl`, `tcl-lsp-server` | `2.2.7-766+gfc403abd` (`f8ff63d6^1`, confirmed) | 2026-12-18 00:40 |

tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (`~/.local/bin`), `LC_ALL=C.UTF-8`. Jim not tested (no jimsh).

## Part 1: replay of chunk 14 receipts (`/home/user/audit/notes/2996/merged-f8ff63d6/`, read-only)

| Claim | Fixed | Base (contrast) | Files |
|---|---|---|---|
| 40/40 `tcl opt` witnesses match tclsh 8.4-9.1 | **40/40 MATCH** | 34/40 (m1 on all 5 releases and m2 on 8.4 fail with `can't read`) | `part1/fixed/opt-witnesses.txt`, `part1/base/opt-witnesses.txt` |
| 15/15 minify `--compact` witnesses (C23, C135) | **15/15 MATCH** | 15/15 | `part1/*/minify-witnesses.txt` |
| C136 `tcl diag --oracle` AGREE on 8.4, 8.6, 9.1 | Reproduced: AGREE or AGREE_CLEAN for all 4 files x 3 dialects. Output is identical on base. | same | `part1/c136{a,b,c,d}-probe-{fixed,base}.txt` |
| 8.4 LSP rename of `م` covers `$م…` | Reproduced: 2 locations (`م` and `$م`) on `w_c23.tcl`, identical on base | same | `lsp/results/*_8.4_w_c23.tcl.rename.txt` |

Caveats on the Part 1 claims:
* The C136 oracle is lenient. In `c136c` (`expr {$café + 1}`) tclsh raises `invalid character "é"` at run time. The analyser reports only the hint W211 and no error, yet the probe prints "AGREE (diagnostic on line 1)". Unchanged vs base.
* The C23 rename claim covers direct reads only. `w_m2.tcl` (`set م 3; if 1 "puts \$متغير"`) renames only the declaration, so the 8.4 read in the quoted script is left behind. The ASCII control behaves the same (see Older O6).

## Part 2: differential testing

Method (scripts in `scripts/`, raw data in `results/`):
* 1029 fixtures (`fixtures/`, index `fixtures/INDEX.txt`).
  * 750 matrix fixtures: 16 key names x 22 contexts, plus other names, top-level variants, adjacency suffixes, arrays and braced names, escapes, 40 sinking/rewrite cases and 25+25 namespace-shape cases.
  * 171 extras: outer reads of namespace stores, dynamic reads, 8.4 low-byte names, colon-run sinking.
  * 108 spelling-alias grid (store spelled X, read spelled Y).
* Names covered: ASCII, `::`-qualified, relative `a::b`, `a:::b`, `a::::b`, lone and multiple colons, `${...}` with spaces or colons, `$a(x)`, `$a($i)`, Arabic, CJK, Cyrillic, accented Latin, combining mark, emoji, and characters whose low byte is a name character under 8.4 (`م`, `š`, `ł`, `数`).
* Contexts covered: quoted and braced `if`/`while`/`for`/`foreach`/`eval`/`uplevel`/`catch`/`switch`, `subst`, braced and unbraced `expr`, nested substitutions, escapes (`\$`, `\[set x\]`, `\u0024`, `\x24`, `\044`), procs and top level.
* Scoring: for each dialect run the original, then `tcl opt`, `tcl minify` and `tcl minify --compact` output on the same pinned tclsh. A cell is MATCH when stdout, exit status and the first stderr line (trace lines vary legitimately) are all equal.
* Fixtures print through `catch`, so error messages are compared in stdout. The `if` and `evalb` contexts for the key names are also uncaught.
* Batching: files go to the tool in batches, with a sentinel `puts @@FXEND_n@@` marking where each fixture's output ends. A single-vs-batch check (96 comparisons, `results/single_vs_batch.txt`) matched except for `--compact` in 8.4, which is explained under the compaction caveat below.
* Compaction caveat. `minify --compact` is all-or-nothing per invocation. One `eval`, `uplevel`, `upvar` or `info` anywhere in the input set disables it for every file in that run. Batch results for `--compact` were therefore vacuous, so `--compact` was re-run (`scripts/minc2.py`) on poison-free sets. These are the 281 fixtures with a local name longer than 1 byte, bisected down to single files when nothing changed. The other 748 fixtures either cannot be compacted, or contain `eval`/`uplevel`/`upvar`/`info`/`trace`/`apply`, which switches compaction off. 14 of 14 sampled single-file runs confirmed compact output equals plain minify output (`results/poison_sample.txt`). Scored cells with `compacted=True`: 1155 per binary.

### Totals (cells = 1029 fixtures x 5 dialects = 5145 per row)

| transform | fixed MATCH / MISMATCH | base MATCH / MISMATCH | changed base to fixed |
|---|---|---|---|
| `tcl opt` | 4772 / 373 | 4618 / 527 | 154 improved, **0 regressed** |
| `tcl minify` | 5107 / 38 | 5107 / 38 | none |
| `tcl minify --compact` | 4841 / 304 | 4841 / 304 | none |

Per dialect (opt mismatch cells, fixed / base): 8.4 = 77 / 143, 8.5 = 74 / 96, 8.6 = 74 / 96, 9.0 = 74 / 96, 9.1 = 74 / 96. See `results/analyse.txt` and `results/matrix.csv` (per cell: fixture, tag, binary, mode, dialect, status, which channel differed, O-codes, tclsh seconds).

* Distinct fixtures with an opt mismatch: 78 on both, **0 on fixed only**, 66 on base only.
* The 38 minify mismatches are benign. They are all `expr {$a: + 1}`-style errors whose message quotes the minified expression text, so only whitespace differs. They are identical on both binaries (repro r13). The same 38 cells are among the 304 `--compact` cells.
* `--compact` mismatches: 304 cells, 266 with non-whitespace differences, 86 fixtures, identical on base and fixed. See Older O7.

### O-codes applied (opt, cells where the code fired at least once; `results/analyse.txt`)

| code | base | fixed |
|---|---|---|
| O100 / O101 / O102 | 58 / 60 / 190 | 58 / 60 / 190 |
| O103 / O104 / O116 / O127 / O130 | 5 each | 5 each |
| O109 | 233 | 233 |
| O112 | 90 | 90 |
| **O126** | **1851** | **1716** |
| O129 | 86 | 86 |

The 135 cells where O126 stopped firing are the improved fixtures.

### Improvements (MISMATCH to MATCH, 66 fixtures, `results/changed.json`)

* Colon-run read by a quoted script: `if`/`catch`/`while`/`for`/`foreach`/`subst`/`expr`/`nest` with `a:::b` on 8.4-9.1.
* `a:::b` plus a suffix (`$a:::b.z`, `-z`, `:z`).
* The 8.4 non-ASCII prefix cases (`$م…`, `$مت`, `$aم…`, `$š…`, `$ł…`, `$数…`), 8.4 only.
* Colon-run `while` loops.
* One cell of the alias grid (store `a:::b`, read `a:::b`).
* Two sinking cases (S-sink-17, S-sink-19).

### Diagnostics (`diag/`, 921 fixtures, `tcl diag --json`)

* tcl8.6 and tcl9.1: 0 files changed.
* tcl8.4: 50 files changed, all hints only. 44 W211 removed and 41 W220 added for the 8.4 non-ASCII name cases (the false "set but never used" becomes the same "assignment never read" hint that ASCII reads already get). 6 W220 became W211 for `$aم` on 8.4, which is right because 8.4 reads the variable `aم`. No E or W-severity change.
* All 12 diag runs were complete and valid (921 files each). The steward's note about a stray `pkill` does not affect them: they ran from 03:46 host time and the Part 1 probes from 02:05-02:09, all after 01:07.

### LSP (`lsp/`; 20 non-ASCII fixtures plus the m2 and c23 witnesses, tcl8.4 and tcl8.6, fixed and base servers)

* Rename: 88 runs. Identical on base and fixed in every case.
  * On 8.4, `$م` in a braced `eval` is included (2 locations), while on 8.6 only the declaration is.
  * A read inside a quoted script is never included (O6).
* Semantic tokens: 44 file x dialect pairs, byte-identical between base and fixed. On 8.4 `$م` is a variable token and on 8.6 it is not.
* Timing: the server start plus rename takes 37-53 s and tokens 6-9 s per run. The machine load average was 40-78 from other agents, so these numbers are not meaningful. No hangs or timeouts.

### Timing and hangs

* No hang: 0 timeouts across 31k tclsh runs (max 0.16 s). Every tool batch exited 0.
* Wall times of tool invocations were dominated by load. A single `tcl opt --source 'set x 1'` took 7-10 s at load 40, of which about 3 s is CPU startup in the debug build. Single-file CPU medians (`results/timing.txt`):

| input | binary | opt | minify | minify --compact |
|---|---|---|---|---|
| fx_0001 | fixed | 2.9 s | 2.9 s | 3.5 s |
| fx_0001 | base | 2.8 s | 3.3 s | 2.9 s |
| `asn.tcl` | fixed | 19.0 s | 3.2 s | 15.9 s |
| `asn.tcl` | base | 16.5 s | 3.2 s | 17.0 s |

* On `asn.tcl`, opt is about 15% slower on fixed in this sample. That is within the noise at this load, and I would not call it a slowdown.
* The `tcl minify --compact` runs on `asn.tcl` took 29 s wall. The fixture-level runs show no regression.

### Corpus (`corpus/`, 100 tcllib 2.0 files from `files100.txt`, a subset of chunk-02's `corpus-files.txt`)

* `tcl opt` outputs (tcl8.6 and tcl8.4) are **byte-identical** between base and fixed: 1,552,049 and 1,552,113 bytes, zero stderr.
* 44 of the files had rewrites (340 rewrites on 8.6). No changed outputs exist, so there is nothing to execute.
* The O-code mix is in `corpus/ocodes.txt`. The files are third-party, so they are listed by path only.

## Problems

### New with #3133 (MATCH on base, MISMATCH on fixed)

**None.** 0 of 5145 opt cells, 0 of 5145 minify cells, 0 of 5145 `--compact` cells. No behavioural difference in diagnostics, LSP or the corpus beyond the improvements above.

### Exposed (in the claimed area, unchanged by #3133)

Textual-read scanners or name-end rules that still disagree with tclsh. Repros are in `repros/*.tcl`, results in `repros/RESULTS.tsv` and `repros/out/`. "after opt" is the output of `tclsh` on the `tcl opt` result. Base and fixed behave the same unless stated.

**E1. A quoted-script read of an array element is not seen, so the element store is deleted (O126).** All dialects; fx_0585, 587, 607, 617, 703.
```tcl
proc p {} {set a(x) 1; if 1 "puts \$a(x)"}
p
```
* `tcl opt` gives `proc p {} {; if 1 "puts \$a(x)"}` (O126).
* tclsh: `1` before, `can't read "a(x)": no such variable` after.
* Other shapes with the same result: `\$a(\$i)`, `\${a(x)}`, `subst "\$a(b)"`.
* Likely cause (hypothesis, not verified in source): the harvest drops `(idx)`, so the base name `a` never matches the element key. A braced `eval {puts $a(x)}` is fine, because the SSA sees that read.

**E2. The same on 8.4 for a non-ASCII array name.** fx_0591, fx_0896, fx_0898 (8.4 only).
```tcl
proc p {} {set م(k) 1; if 1 "puts \$م(k)"}
p
```
* tclsh 8.4: `1`. After opt: `can't read "م(k)"`.
* `has_element_substitution` (elimination.rs, around line 736) still uses an ASCII-only name loop, which the PR left untouched. This is the closest sibling of the fixed scanners.
* fx_0897 (8.5+): `set a(k) 1; ... \$aم(k)` loses its "variable is array" error. Same cause.

**E3. A `$` produced by a `\u`, `\x` or octal escape in a quoted script is not seen.** fx_0648, 649 (8.4 non-ASCII), 650, 651. Siblings of known #3132 (`\[set x\]`).
```tcl
proc p {} {set x 3; if 1 "puts \u0024x"}
p
```
* tclsh: `3`. After opt: `can't read "x"`. `\x24x` and `\044x` behave the same.

**E4. Colon-run spelling aliases are not unified.** tclsh treats `a::b`, `a:::b`, `a::::b`, `::a::b` and `::::a::b` as one variable (from the global namespace). The harvest compares spellings as text. fx_0745 and the 108-cell grid, fx_0922 onward.
```tcl
namespace eval a {}
proc p {} {set a:::b 3; set a::b 4; if 1 "puts \$a:::b"}
p
```
* tclsh: `4`. Base: `can't read "a:::b"`. **Fixed: prints `3`, a wrong value instead of an error.**
* Grid, quoted read, fixed (rows are the store spelling, columns the read spelling; `.` MATCH, `x` MISMATCH):

```
            a::b a:::b a::::b ::a::b ::a:::b ::::a::b
a::b          .    x     x      x       x       x
a:::b         x    .     x      x       x       x
a::::b        x    x     .      x       x       x
::a::b ... all .     (absolute stores are exempt)
```
  Base differs only in the `a:::b` row: its diagonal cell is `x`.
* Reads written as a different spelling of the same variable are still unseen after #3133. The reader through `$::a::b` is in repro r09.

**E5. `minify --compact` does not rewrite `$name` inside quoted scripts or subst strings.** This is the C23 area, and it is unchanged vs base.
```tcl
proc p {} {set م 3; if 1 "puts \$متغير"}
p
```
* This is the PR's own m2 witness. The 8.4 `--compact` output is `proc p {} {set a 3;if 1 "puts \$متغير"};p`, and tclsh 8.4 then gives `can't read "م"` (r15).
* Hence the "C23 verified on all five releases" statement covers only the three listed #2667 witnesses.
* ASCII form: see O7.

### Older (not in the #3133 area, same on base and fixed)

**O1. `#3134` census (relative namespace store inside a proc), unchanged by the PR.** The 108-cell grid, repros r08, r10 and r11, and fx_0754, 758, 766, 778, 790, 826.
* Relative stores (`a::b`, `a:::b`, `a::::b`) are deleted whenever the proc itself also reads the variable, because O109 plus O102 forward the literal and drop the store. This happens for **every** read form: direct, quoted, and read after return.
  * Example: `proc p {} {set a::b 3; puts $a::b}; p; puts $a::b` gives `3` then `can't read "a::b"` after opt.
  * It also affects `n::v`, `a::b::c`, a read via `namespace eval a {set b}` (r10), and a read by a different spelling (`::a::b`, r09).
* Absolute stores (`::a::b`, `::::a::b`, `::g`) are never deleted. So are the shapes `م::a` and `café::z`, so they are not affected.
* Changed by #3133: only the one grid cell where a quoted read is spelled identically to the store, and the store is `a:::b`.
* `a::b` and `a::::b` identically spelled in a quoted read already matched on base.
* Store with no in-proc read, read only after return: kept (not deleted) in all spellings.

**O2. Optimiser O112 on `switch 1 1 "puts \$x"`.** fx_0816, r06.
```tcl
proc p {} {set x 3; switch 1 1 "puts \$x"}
p
```
* The quoted arm body is inlined as if it were braced, giving `puts \$x`. tclsh: `3`. After opt: `$x`.

**O3. O126 on by-name reads in an eval script.** fx_0687, 688, 698, 699, r05.
```tcl
proc p {} {set vvv 3; return [eval {set vvv}]}
puts [p]
```
* tclsh: `3`. After opt: `can't read "vvv"`. Also `eval "set live"`.

**O4. O126 removes a store whose command is itself a syntax error, which changes the error.** r12.
```tcl
proc p {} {set {a b}(c) 1; puts hi}
p
```
* tclsh: `extra characters after close-brace`. After opt: `hi`.

**O5. Known issues, excluded.**
* #3132: fx_0646 is `\[set x\]`.
* #3131: no fixture, since `apply` was not used.
* #3134: see O1.

**O6. LSP rename leaves reads inside quoted scripts behind.** The ASCII control behaves the same (`lsp/ctl/*.rename.txt`: rename of `x` in `if 1 "puts \$x"` gives 1 location, in `eval {puts $x}` gives 2). The 8.4 `$متغير`/`$م` quoted read is therefore not renamed either.

**O7. `minify --compact` miscompiles quoted-script reads, ASCII too.** 266 mismatching cells, 86 fixtures, identical on base and fixed (`results/minc_mismatch_summary.json`).
```tcl
proc p {} {set long 3; if 1 "puts \$long"}
p
```
* Output: `proc p {} {set a 3;if 1 "puts \$long"};p`. tclsh: `3` before, `can't read "long"` after.
* Same for `subst "\$long"`, `expr "\$long + 1"` and `foreach e 1 "puts \$long"`.
* A second shape: a local named `a:` is compacted to `a`, and then `${a}:` or `$a:` starts to read it. An error becomes `3:` (fx_0161, 170, 175, 672; fx_0747 for `a:b`).

**O8. Benign minify differences.** 38 cells (fixed and base): the error text of `expr {$a: + 1}`-style failures quotes the whitespace-stripped expression. Not a behaviour change.

## Not tested

* Jim.
* C176 (TclVM), which is out of scope.
* Compaction on fixtures containing `eval`/`uplevel`/`upvar`/`info`, which is disabled by design (sampled).
* Non-debug builds.

## Files

* `fixtures/` (1029 `.tcl` plus `INDEX.txt`)
* `scripts/` (generators, `transform.py`, `score.py`, `minc2.py`, `score_minc.py`, `analyse.py`, `diag_run.sh`, `diag_cmp.py`, `lsp_run.py`, `corpus.sh`, `repro_run.py`, `timing.py`, `single_vs_batch.py`, `part1_replay.sh`)
* `results/` (`scores.json`, `matrix.csv`, `changed.json`, `analyse.txt`, `opt_mismatch_summary.json`, `minc_mismatch_summary.json`, `raw/` batch outputs, `out/` per-fixture transformed Tcl)
* `part1/`, `diag/`, `lsp/`, `corpus/`, `repros/`
