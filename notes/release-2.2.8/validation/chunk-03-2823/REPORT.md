# Chunk 03 / #2823 validation: PR #3091 "taint: follow writes through same-frame aliases to T100 sink"

Validator report for the steward. Nothing was committed, pushed, commented or filed. No product code was changed and nothing was built.

## Verdict: PARTIAL

- **Part 1 (claims replay): PASS.** The 7 audit repros on Tcl 8.4 to 9.1, CLI and settled LSP, give 70/70 expected cells (35/35 CLI-equals-LSP). T100 fires on the `upvar 0`, `global` and root-spelling forms. It does not fire on the earlier-read and unrelated-cell controls. The 79-case alias regression replays 389/389 on the fixed binary.
- **Part 2 (adversarial, 568 oracle-scored fixtures + 15 static-only, 5 dialects CLI, 2 dialects LSP): the fix does what it claims and no warning was lost, but it is not complete and it adds some false positives.**
  - No T diagnostic that the base binary reported is missing on the fixed binary (0 lost). 249 fixtures change; 1111 fixture x dialect cells improve (FN to TP).
  - 2 new false-positive classes (section "New with #3091"): a write in a branch or loop that never runs (`foreach i {}`, `set c 0; if {$c}`, `for {} {$i < 0}`) now reaches an alias read, and `global x` inside `namespace eval` is treated as a link on Tcl 9. The first has an older root cause (the alias-free form already warns on base). A third candidate (braced `expr`) is documented T100 behaviour and a fourth (`eval "puts $x"`) turned out to be a true positive.
  - Same-frame alias forms that the PR title covers but that still miss T100 (arrays, root-frame qualified-name twins, alias then `return`/call argument, `{*}` links): section "Exposed".
  - The #3095 clean-overwrite warning is confirmed unchanged (6 fixtures).
- Why not PASS: the "verified" claim holds for what it names, but several same-frame alias shapes in the claimed area still miss, and two new FP classes appear. Why not FAIL: nothing regresses a previously correct result in a way a user would call a bug; the new FPs are low severity and the main one has an older root cause that the fix makes reachable through aliases.

## Binaries

| role | path | `--version` | mtime (UTC) | notes |
|---|---|---|---|---|
| fixed | `/home/user/rc3/target/debug/tcl` and `tcl-lsp-server` | `tcl 2.2.7-766+gfc403abd` | 2026-12-18 00:40:57 | merge of PR #3091 into `rust` |
| base | `/home/user/rc2/target/debug/tcl` and `tcl-lsp-server` | `tcl 2.2.7-711+ged81f841` | 2026-12-17 23:39:40 | `rust` commit before the merge (`git diff --stat ed81f841 fc403abd` = exactly the 12 files of the PR) |
| oracle | `/root/.local/bin/tclsh8.4` to `tclsh9.1` | 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | | `~/.local/bin` is `/root/.local/bin` here |

The tcl-probe freshness check compares against the checkout (`7bd3ca6637`, a different commit), so `--require-fresh` was not used; binary identity is by the version string above.

## Part 1: replay of chunk 03's receipts (fixed; base shown for contrast)

Run with the official `tcl_probe.py diag` and `tcl_probe.py lsp diagnostics --settle` per case and release (scripts/part1.py, raw JSON in `part1/raw-fixed.json` and `part1/raw-base.json`; table in `part1/part1-summary.md`). Positions: CLI is **1-based** line:col, LSP is **0-based** line:col.

| case | tclsh 8.4 to 9.1 (stdin `puts inbound`) | T100 expected | base CLI / LSP | fixed CLI (1-based) | fixed LSP (0-based) | cells as expected |
|---|---|---|---|---|---|---|
| upvar-exact | inbound | yes | none / none | 5:10 | 4:9 | 10/10 |
| global-exact | inbound | yes | none / none | 5:10 | 4:9 | 10/10 |
| root-exact | inbound | yes | none / none | 3:6 | 2:5 | 10/10 |
| direct-taint-control | inbound | yes | 3:6 / 2:5 | 3:6 | 2:5 | 10/10 |
| earlier-read-control | clean | no | none / none | none | none | 10/10 |
| unrelated-cell-control | clean | no | none / none | none | none | 10/10 |
| clean-overwrite-control | clean | no (known #3095: warns) | 5:10 / 4:9 | 5:10 | 4:9 | 10/10 as "unchanged" |

- 7 cases x 5 releases x 2 surfaces = 70 cells; CLI equals LSP in all 35 pairs. All seven scripts exit 0 with empty stderr under tclsh.
- **79-case alias regression** (`diag_follows_taint_through_a_same_frame_alias`): not run through cargo (no build allowed; the real test takes about 15 minutes). The 79 cases were parsed out of `rust/tcl-cli/tests/cli.rs` at `fc403abd` and run with the same arguments (`tcl diag --json --dialect D --source SRC`), asserting the same exact T100 position set (scripts/part1_regress.py, `part1/regress-fixed.json`). Result: **389/389** case x dialect cells match (79 x 5 less the `{*}`/`namespace upvar` cases skipped on 8.4).
- tclsh agreement with the test's expectations: 75 of 79 cases agree on all five releases. The other four: two are the documented #3095 clean-overwrite cases (0-based indexes 6 and 29 in the test's case array; tclsh prints `clean`, the test expects a warning). The other two (indexes 24 and 33) put the tainted value in command-head position: tclsh fails with `invalid command name "puts MARK"`, which is the tainted text being executed, so the warning is right.
- Base was not replayed through the 79 cases (run abandoned for load reasons); the 7 audit repros on base show the bug (no T100 on the three alias forms, T100 on the direct control).
- Incremental edit check on the fixed server (scripts/lsp_edit.py, `results/lsp-edit-fixed.json`): 8 successive `didChange` versions of one document (clean write, tainted write, read moved before the write, link retargeted, link restored, link deleted, `global` form added then removed): 8/8 settled diagnostics follow the edit (T100 at 0-based 4:9 exactly when expected). No stale cell fact.

## Part 2: adversarial fixtures

### Method

- `scripts/gen.py` generates 583 fixtures (`fixtures/*.tcl`, `fixtures/manifest.json`): each is a runnable Tcl script whose tainted value, if it reaches the sink, runs a marker command that prints `MARK`.
- **Truth** comes from `scripts/oracle.py`: every fixture runs under tclsh 8.4, 8.5, 8.6, 9.0, 9.1 with the payload on stdin/argv/env; `MARK` in stdout = the tainted value reached the sink. 568 fixtures are oracle-scored; 15 are static-only (12 iRules, 3 socket-read fixtures: no oracle). A release where tclsh cannot run the fixture (for example `dict` on 8.4) is N/A for that release. Raw: `results/oracle.json`.
- **Surfaces.** CLI `tcl diag --json` on 5 dialects (tcl8.4, 8.5, 8.6, 9.0, 9.1), fixed and base. Settled LSP on tcl8.6 (127 fixtures) and tcl9.0 (60 fixtures), fixed and base, plus 33 problem fixtures and 21 minimal repros. A hit is a T100 (T105 for `interp eval`) on the sink line.
- Batches: the CLI was run with many files per invocation because the host was heavily oversubscribed (load average 30 to 60 on 4 cores). A random sample of 30 fixtures run one per invocation gave identical diagnostics (all codes) to the batch run, fixed and base (`results/single-*.json`).
- **Truth overrides (two, by hand).** `eval "puts $x"` embeds the tainted text in the evaluated script, so the payload `hello; puts MARK` runs code on 8.4 to 9.1 (see `repros/new2-quoted-eval-data-only.tcl`): T100 there is correct, so `k-sink-quoted-eval` and `m-quoted-eval` are scored as truth = positive. Everything else uses the oracle result as is.
- Fixture groups (counts in `fixtures/manifest.json`): A alias form x writer (132), B top-level/root/namespace/colon spellings (39), C alias chains 2 to 64 deep (27), D arrays (43), E sinks (48), F sources (36), G controls and tricky TPs (75), H cross-proc (20), I performance (29), J iRules (12, static), K new-FP hunters and hidden links (59), L alias-free writer controls (36), M alias-free analogues of each finding (27).
  - Alias forms: `upvar 0`, `upvar #0`, `upvar 1/2`, `global` (proc, top level, multiple names), `variable`, `namespace upvar` (absolute and relative), `::x`, `::ns::x`, `ns::x`, `:x`, `:::x`, alias of alias, alias to array element / whole array / `$a($k)`, `interp alias` to `set` and to `upvar`, computed names, `{*}` expansion, links inside `if`, `catch`, `try`, loops, `eval`, `uplevel`, `apply`, command substitution.
  - Writers: `set`, `append`, `lappend`, `incr`, `dict set`, `gets`, `read`, `regexp`, `regsub`, `scan`, `binary scan`, `lassign`, `foreach`, `array set`.
  - Sources (from the registry, probed on direct flows first): `gets`, `read`, `chan gets`, `chan read`, `$argv`, `$env()`, `exec`, socket reads; iRules `HTTP::uri`, `HTTP::header`.
  - Sinks that fire on a direct flow: `eval`, `uplevel`, `subst`, unbraced `expr`, `interp eval` (T105), `exec`, `open |`, `source`, `apply`; plus the non-code sinks T101 `puts`, T102 option injection, T103 regex, T104 `socket` (`results/extra-sinks.json`). `after`, `trace add variable` and `namespace eval` are not sinks even on a direct flow.
  - Controls that must not warn: untainted write, constant overwrite through the same spelling, unrelated cell, read before the write, link bound after the sink, different frame, retargeted alias, dead link, branch-only link, empty loop, unrelated array element, distinct namespace variable, `:x` vs `::x`.
  - Cross-proc: helper writes through `upvar 1/2`, `upvar #0`, `global`, namespace variable, then caller sinks; and the reverse.

### Totals (CLI, T100/T105 at the sink line, truth = tclsh per release)

| binary | dialect | TP | FN | TN | FP | N/A | timeout |
|---|---|---|---|---|---|---|---|
| base | tcl8.4 | 54 | 307 | 102 | 8 | 68 | 0 |
| base | tcl8.5 | 62 | 362 | 105 | 8 | 2 | 0 |
| base | tcl8.6 | 62 | 390 | 105 | 8 | 1 | 2 |
| base | tcl9.0 | 62 | 362 | 107 | 8 | 0 | 0 |
| base | tcl9.1 | 62 | 389 | 107 | 8 | 0 | 2 |
| **base** | **all** | **302** | **1810** | **526** | **40** | 71 | 4 |
| fixed | tcl8.4 | 232 | 129 | 100 | 10 | 68 | 0 |
| fixed | tcl8.5 | 282 | 142 | 103 | 10 | 2 | 0 |
| fixed | tcl8.6 | 309 | 143 | 103 | 10 | 1 | 2 |
| fixed | tcl9.0 | 282 | 142 | 104 | 11 | 0 | 0 |
| fixed | tcl9.1 | 309 | 143 | 104 | 11 | 0 | 1 |
| **fixed** | **all** | **1414** | **699** | **514** | **52** | 71 | 3 |

- Recall (TP/(TP+FN)): base 14.3%, fixed 66.9%. Precision (TP/(TP+FP)): base 88.3%, fixed 96.4%.
- N/A: a feature the release lacks (`dict`, `lassign`, `apply`, `chan`, `namespace upvar`, `{*}` on 8.4). Timeouts: `i-branches-2000` and `i-root-many-1500` exceed 300 s wall (about 45 CPU seconds) on **both** binaries (older scalability limit).
- The analyser gives the same warn/no-warn answer in all five dialects for every fixture, among the releases where tclsh can run it (0 fixtures differ across dialects, fixed or base). It does not model the 8.x/9.x difference in `global` inside `namespace eval` (N2).
- All 52 fixed FP cells: 30 are the six #3095 clean-overwrite fixtures (identical on base); 10 are alias-free `foreach i {}` and braced-`expr` analogues that warn on base too; 12 are clean on base (5 `foreach i {}`, 5 braced `expr` which is by design, 2 `global` in `namespace eval` on 9.x; see problems). The ad-hoc follow-up probes `fixtures/adhoc-*.tcl` (dead branches, mirror clean-overwrite cases) are not in these totals.

By category (all dialects; per-fixture matrix in `results/matrix.tsv`):

| category | fixtures | base TP/FN/TN/FP | fixed TP/FN/TN/FP |
|---|---|---|---|
| A alias form x writer | 132 | 0/620/0/0 | 510/110/0/0 |
| B top-level spellings | 39 | 10/131/48/0 | 96/45/48/0 |
| C chains | 27 | 0/125/10/0 | 125/0/10/0 |
| D arrays | 43 | 0/149/65/0 | 20/129/65/0 |
| E sinks | 48 | 39/197/0/0 | 156/80/0/0 |
| F sources | 36 | 28/131/0/0 | 99/60/0/0 |
| G controls | 44 | 0/0/189/30 | 0/0/189/30 |
| G tricky TPs | 31 | 59/94/0/0 | 113/40/0/0 |
| H cross-proc | 20 | 0/79/20/0 | 0/79/20/0 |
| I performance | 29 | 0/54/0/0 | 53/2/0/0 |
| K FP hunters | 40 | 0/10/187/0 | 5/5/177/10 |
| K hidden links / FN hunters | 19 | 5/85/2/0 | 56/34/0/2 |
| L alias-free writer controls | 36 | 101/75/0/0 | 101/75/0/0 |
| M alias-free analogues | 27 | 60/60/5/10 | 80/40/5/10 |

Chains of 2 to 64 aliases, forward and reverse, are all caught on the fixed binary (125/125 TP), and so are literal links made in `if`, command substitution, `catch`, `try`, loops and `eval`/`uplevel 0` scripts.

LSP (settled, fixed vs base):

| surface | binary | fixtures | TP | FN | TN | FP |
|---|---|---|---|---|---|---|
| LSP tcl8.6 | fixed | 127 | 63 | 29 | 32 | 3 |
| LSP tcl8.6 | base | 127 | 8 | 84 | 32 | 3 |
| LSP tcl9.0 | fixed | 60 | 39 | 12 | 9 | 0 |
| LSP tcl9.0 | base | 60 | 1 | 50 | 9 | 0 |

CLI and LSP agree on every compared fixture (0 mismatches in 506 LSP-vs-CLI comparisons of the same binary and dialect: the main subsets plus the problem and repro subsets; `results/lsp-tables.md`, `results/lsp2-*`, `results/lsp3-*`). LSP positions are 0-based line:col of the same T100 as the CLI's 1-based position.

Non-code sinks through an alias (CLI tcl8.6, `results/extra-sinks.json`, 24 files): T101 (`puts`), T102 (`file delete`), T103 (`regexp` pattern), T104 (`socket`), T105 (`interp eval`) and T100 (`eval`) are all reported through `upvar 0`, `global` and root-spelling flows on fixed and none on base; the direct forms are reported on both.

iRules (dialect `f5-irules`, static only, no oracle; source `HTTP::uri` / `HTTP::header`): through `upvar 0` and `global` aliases `eval` gets T100 and `HTTP::respond ... content $x` gets IRULE3001 on fixed, neither on base; the three controls (clean write, unrelated cell, read before write) and the `HTTP::respond` clean control stay quiet. `HTTP::redirect $x` is not a registered sink even on a direct flow (not scored).

### Every fixture whose result changed between base and fixed

249 fixtures, 1131 cells (`results/changes.tsv` has every fixture x dialect row with base outcome, fixed outcome and verdict; `results/tables.md` has the per-fixture list):

| verdict | cells | what |
|---|---|---|
| improvement | 1111 | FN to TP (T100 now reported through the alias) |
| regression | 12 | TN to FP: `k-foreach-empty-write` (5 dialects), `k-sink-braced-expr` (5), `k-nseval-global-link-colon-read` (tcl9.0, tcl9.1) |
| neutral | 8 | tclsh cannot run the fixture on 8.4 (no oracle) |

No cell goes from a correct T100 on base to no T100 on fixed (0 lost diagnostics of any T code). The only other non-T differences: one extra IRULE3001 (the iRules `respond` improvement) and 10 cells lose `W211` ("r set but never used") on two `set r [upvar 0 x y]` fixtures because `eval $x` is no longer folded to a literal when x is linked to another cell (likely neutral: `eval` of an unknown value may read `r`; `puts $x` in the same fixture keeps W211). 15 extra T102 cells are the usual companion of T100 on `exec` (the direct `exec` form gives T100 + T102 on base).

### Problems

Classification: **New with #3091** = clean on base, wrong on fixed. **Exposed** = in the claimed area (same-frame alias taint), wrong on fixed and on base, unchanged. **Older** = the same miss exists without any alias (alias-free analogue fixtures in group L/M fail identically). Minimal repros are in `repros/` (all run on the 5 releases; machine-readable in `results/repros.json`, side-by-side table in `results/repro-table.md`). In every repro stdin is `puts MARK` unless stated.

#### New with #3091

**N1. A write in a branch or loop that never runs still taints the sink when it goes through an alias (low to moderate).** `repros/new1-foreach-empty-write.tcl`:

```tcl
proc p {} {
    set x {puts clean}
    upvar 0 x y
    foreach i {} {set y [gets stdin]}
    eval $x
}
p
```

- tclsh 8.4, 8.5, 8.6, 9.0, 9.1: prints `clean`.
- base: no T100. fixed: **T100 at CLI 5:10 (1-based), LSP 4:9 (0-based)**, all five dialects.
- Same family (base: no T100 in both; fixed: T100 on all five dialects, tclsh prints `clean` on all five releases):
  - `repros/new1b-constant-variable-condition.tcl`: `set c 0; if {$c} {set y [gets stdin]}` before `eval $x`: **CLI 6:10, LSP 5:9**.
  - `repros/new1c-for-never-true.tcl`: `for {set i 0} {$i < 0} {incr i} {set y [gets stdin]}`: **CLI 5:10, LSP 4:9**.
  - Also `set n 3; if {$n > 5} {set y [gets stdin]}` (`fixtures/adhoc-s10.tcl`, CLI 8:10). Quiet and correct: literal `if {0}` (`adhoc-s1`), `if {1} {} else {...}` (`adhoc-s2`), constant `switch` arm (`adhoc-s4`), `info exists` on an unset name (`adhoc-s8`), `"a" eq "b"` (`adhoc-s9`), `1 || [set y ...]` (`adhoc-s11`), `while {0}` (`k-while0-dead-write`). The truly-taking forms `while {1} {set y ...; break}` and `catch {set y ...}` (`adhoc-s5`, `adhoc-s7`) are correct TPs on fixed (base: none).
- Root cause is older, and `repros/older5-const-condition-alias-free.tcl` shows it: the alias-free `set x {puts clean}; set c 0; if {$c} {set x [gets stdin]}; eval $x` already warns on base at CLI 5:10 / LSP 4:9 (also `for` with a false condition and `foreach i {}`: `fixtures/m-foreach-empty.tcl`). SCCP/loop-entry facts do not remove those writes from the SSA taint chain, and #3091 now feeds them to alias reads. The `set debug 0; if {$debug} {...}` idiom makes this the most likely user-visible new warning.

**N2. `global x` inside `namespace eval` is modelled as a link on Tcl 9 (low, exotic).** `repros/new3-global-in-namespace-eval-9x.tcl`:

```tcl
set ::x {puts clean}
namespace eval nq {
    global x
    set x [gets stdin]
    eval $::x
}
```

- tclsh 8.4, 8.5, 8.6: `MARK` (the link works). tclsh **9.0.5 and 9.1.0: `clean`** (no link in a namespace-eval frame).
- base: no T100. fixed: T100 at CLI 5:10 / LSP 4:9 on all five dialects, so it is right on 8.x and a false positive on `tcl9.0`/`tcl9.1`.

Candidates examined and **not** counted as problems:
- `eval "puts $x"` through an alias (`k-sink-quoted-eval`): the tainted text becomes part of the evaluated script. Payload `hello; puts MARK` prints `hello MARK` on all five releases. T100 is correct.
- `expr {$x}` through an alias (`k-sink-braced-expr`): T100 documents braced `expr` operands as a sink, and the alias-free form warns on base. By design.

#### Exposed (claimed area, unchanged, same on base and fixed)

Position where the missing T100 would belong (the `$var` word after `eval`; CLI 1-based line:col / LSP 0-based line:col). Neither binary reports anything, CLI or LSP, in any dialect:

| repro | missing T100 at CLI / LSP |
|---|---|
| `exp1-array-whole-alias`, `exp1b-array-element-alias` | 5:10 / 4:9 |
| `exp2-qualified-twin-root` | 4:6 / 3:5 |
| `exp2b-triple-colon` | 3:6 / 2:5 |
| `exp2c-upvar-qualified-root-relative-read` | 5:6 / 4:5 |
| `exp4-return-value` | 8:6 / 7:5 |
| `exp4b-call-argument` (sink in the callee) | 1:20 / 0:19 |
| `exp5-upvar-expansion` | 5:10 / 4:9 |
| `exp6-uplevel-global-write` | 6:6 / 5:5 |
| older: `older1-regexp-output` | 4:10 / 3:9 |
| older: `older2-argv-colon` | 3:10 / 2:9 |
| older: `older3-cross-proc-upvar1` | 8:10 / 7:9 |
| older: `older4-variable-cross-frame-read` | 6:6 / 5:5 |

Each repro prints `MARK` on all five releases (except 8.4 for `{*}`: syntax error there) and draws no T100 on fixed or base, CLI or LSP, in any dialect.

- **E1. Aliases of arrays (131 FN cells over 27 fixtures; `results/fn-families.md`).** The alias-free array forms warn (`l-direct-arr-*`). `repros/exp1-array-whole-alias.tcl`:

  ```tcl
  proc p {} {
      set a(k) {puts clean}
      upvar 0 a b
      set b(k) [gets stdin]
      eval $a(k)
  }
  p
  ```

  Same for `upvar 0 a(k) y` (`repros/exp1b-array-element-alias.tcl`), `$a($k)` keys, both directions, `set/append/gets/lappend` writers, `global a` plus `$::a(k)`. The only array alias form caught is the forward whole-array form with a variable key (`set b($k) ...; eval $a($k)`, 4 fixtures, 20 cells); the same form with the constant key `k` misses.
- **E2. Qualified-name twins at the root frame (7 fixtures, 35 cells).** The PR keys `x` and `::x`; the namespace-qualified and odd spellings are not joined:
  - `repros/exp2-qualified-twin-root.tcl`: `set ::nq::x {puts clean}; set nq::x [gets stdin]; eval $::nq::x`.
  - `repros/exp2b-triple-colon.tcl`: `set x ...; set :::x [gets stdin]; eval $x`.
  - `repros/exp2c-upvar-qualified-root-relative-read.tcl`: `upvar 0 ::nq::x y; set y [gets stdin]; eval $nq::x`. (Reading it as `$::nq::x` works, T100 at 5:6; the proc-body version also works.)
  - Alias-free analogues with identical spelling on both sides warn (`m-ns-abs`, `m-ns-rel`, `m-triple-colon`).
- **E3. Taint through an alias is lost when it leaves the proc (10 cells).** Reading the alias partner feeds `set w $x` and `eval $x` correctly, but not `return $x` or a call argument. `repros/exp4-return-value.tcl` and `repros/exp4b-call-argument.tcl`. Alias-free `return`/argument flow is TP (`m-return-flow`, `m-arg-flow`).
- **E4. `upvar 0 {*}{x y}` and computed link names (65 cells over 15 fixtures).** `repros/exp5-upvar-expansion.tcl` (8.5+). The computed-name case is the "dynamic link target stays opaque" residual listed on #3095; the `{*}` expansion form is a sibling of it.
- **E5. Write through an `uplevel #0` script, read by the `::x` spelling (14 cells over 3 fixtures).** `repros/exp6-uplevel-global-write.tcl`; also an `apply` lambda doing `upvar 1`. A direct `uplevel 0 {set x ...}` write is TP.
- **E6. Known #3095: a clean overwrite through the other spelling still warns.** `repros/known1-clean-overwrite-3095.tcl`: T100 at CLI 5:10 / LSP 4:9, tclsh prints `clean`, identical on base and fixed, all five dialects. Six fixtures reproduce it: `g-clean-overwrite-other-spelling`, `-global`, `-global-rev`, `-root`, `-root2`, `-chain` (30 FP cells). `g-clean-overwrite-other-spelling2` and `g-same-spelling-overwrite-*` are correctly quiet.

#### Older (same miss without any alias; not caused or fixed by #3091)

- **O1. Writers whose output is not tainted:** `regexp`, `regsub`, `scan`, `binary scan` output variables and `incr` with a tainted amount (`repros/older1-regexp-output.tcl`, `fixtures/l-direct-*`; 100 FN cells).
- **O2. Sources not recognised:** `$::argv`, `$::env(..)` (`repros/older2-argv-colon.tcl`, run with the payload as argv[0]), `global argv` then `$argv` inside a proc, and top-level `$env(FOO)` (85 cells). Top-level `$argv` works.
- **O3. Sinks that never fire:** `after`, `trace add variable`, `namespace eval` (not registered), and sinks nested in another command: `close [open |$x w]`, `puts [eval $x]` (`m-open-nested-close`, `m-sink-mid-statement`; 90 cells).
- **O4. Cross-proc flows (134 cells over 27 fixtures):** a helper writing through `upvar 1/2`, `upvar #0`, `global` or a namespace variable and the caller (or top level) sinking, and the reverse (`repros/older3-cross-proc-upvar1.tcl`; group H and `m-global-helper-*`). The alias-free `set ::g` in a helper then `eval $::g` also misses.
- **O5.** Writes from a `trace` callback or through `interp alias {} ux {} upvar 0 x`; the variable link in a `namespace eval` frame read from the root frame (`repros/older4-variable-cross-frame-read.tcl`); `namespace eval nq {set x ...}` falling back to the global `x` on 8.x (`k-nseval-x-vs-colon-x`, 15 cells).

All of these are on the fixed binary exactly as on base. The FN families with fixture lists are in `results/fn-families.md`.

### Performance

`scripts/run_cli_single.py` times one `tcl diag` per run (CPU and wall; results/perf-*.json, `results/perf-table.md`). The host load average was 30 to 60 on 4 cores, so wall time is meaningless (every run exceeds 5 s wall, base and fixed alike; an idle `tcl diag` of a 6-line file costs about 2 s CPU) and the CPU column is inflated by contention. Read the ratios.

- 54 perf fixtures x 2 dialects (tcl8.6, tcl9.1), fixed vs base CPU: median ratio 1.02, maximum 1.51.
- Slowest relative to base: `i-many-aliases-one-cell-1000` (1000 aliases of one cell, each written): 37.6 CPU s fixed vs 26.6 base (x1.41); 400 aliases 12.8 vs 9.9; 100 aliases 4.7 vs 6.1. Both binaries grow faster than linearly here.
- 200-deep alias chain: 5.3 vs 4.8 CPU s. 600 wide aliases: 15.3 vs 13.4. 28 stacked may-alias diamonds: 4.7 vs 5.5. Links inside 3, 6 and 10 nested loops: no change (3.4 to 4.0 CPU s on both).
- No hang attributable to #3091. Two inputs exceed 300 s wall (about 45 CPU s) on **both** binaries and are older scalability limits: `i-branches-2000` (2000 sequential `if` statements with a write in each) and `i-root-many-1500` (3000 root-frame statements).
- Chains of 10 and more, alias chains up to 64 in the main run: all scored correctly with no timeout.

### Corpus differential

Scope. `results/corpus-files.txt` lists the 1561 `.tcl` files under `/home/user/tcl-lsp/tmp/` that were considered: all of `tcllib-2.0`, and the `library/` trees of Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 and Tk 8.4.20 to 9.1.0 (third-party files, listed by path only, never copied). A taint warning cannot differ in a file with no taint source or no alias construct, so the run is restricted to files of at most 30 KB that mention `upvar` or `global` and a source word (`gets`, `read`, `argv`, `exec`, `socket`, `chan gets|read`, `clipboard`, `env(`, `HTTP::`): **202 files** (`results/corpus-files-all-202.txt`; run as two halves, `corpus-files-filtered.txt` and `corpus-files-filtered-b.txt`, 101 files each). Each file uses the dialect of the library it belongs to (tcllib uses tcl8.6). Fixed and base were run with the same arguments, 5 files per invocation, all diagnostics kept. The other 1359 files were not run (no alias plus source combination, or larger than 30 KB; the host was too loaded for a full run).

Result (`results/corpus-diff.txt`, `scripts/corpus_diff.py`; raw `results/corpus-all-fixed.json`, `corpus-all-base.json`):

| | fixed | base |
|---|---|---|
| files run | 202 | 202 |
| errors / timeouts | 0 | 0 |
| diagnostics with a `T` prefix | 119 (T100 89, T101 20, T102 2, T103 3, TK1003 5) | 119 (same) |
| **new T warnings (fixed only)** | **0** | |
| **lost T warnings (base only)** | **0** | |
| differences in any other code | 0 | |

(TK1003 is a Tk lint code, not a taint code.)

Hand check. Because nothing differs there is nothing new to adjudicate, so I checked why and spot-checked the shared warnings:
- The 101-file first half contains 139 `global` statements (47 files) and 86 `upvar` statements with a literal target (10 files, for example `tcllib-2.0/modules/fumagic/rtcore.tcl`, `doctools2idx/parse.tcl`, `fileutil/traverse.tcl`, `http/autoproxy.tcl`, `rest/rest.tcl`), so the new code ran on them; none of them carries taint from a source to a sink in a way that changes a result. The dominant alias idiom in the whole set is `upvar #0 $token state` / `upvar 0 $st state` (computed name: aes, bee, blowfish, crc, mime/mbot), which stays opaque in #3091 (known residual, #3095).
- Spot check of shared T100s: `tcl8.4.20/library/ldAout.tcl:206:15` (`eval exec $ccCommand`, a command line built from `$cc` and options: a real flow); `tcl8.5.19/library/init.tcl:91:6` and `:107:6` and the `http1.0/http.tcl` operand warnings are braced-`expr` operand warnings ("numeric coercion may misinterpret", the documented T100 form). All identical on base and fixed.
- Conclusion: the PR is inert on real library code in this sample. It adds no warning (no new false positive) and loses none.

## Notes on the run

- The host was shared with other validators and heavily oversubscribed; the container was restarted once mid-run and all background work was re-run. Wall times are not meaningful; CPU times are quoted.
- I made a process-management slip: early on I used `pkill -f "tcl diag --dialect"` to stop my own runaway runs. The pattern is not specific to my processes, so it may have killed other validators' `tcl diag --dialect ...` runs at about 01:07 (host clock). Later cleanups used process ids checked against my working directory. The steward may want to tell the other validators.
- Not done: the cargo test itself (no builds); a base replay of the 79 cases; the full 1561-file corpus (202 files ran; see the corpus section for the scope).

## Files (all under `/home/user/audit/notes/release-2.2.8/validation/chunk-03-2823/`)

| path | what |
|---|---|
| `REPORT.md` | this file |
| `scripts/gen.py` | fixture generator (all fixtures are produced by this script) |
| `scripts/oracle.py`, `results/oracle.json` | tclsh 8.4 to 9.1 truth per fixture |
| `scripts/run_cli_batch.py`, `run_cli_single.py`, `run_lsp.py`, `lsp_edit.py`, `part1*.py`, `run_repros.py`, `corpus.py`, `extra_sinks.py` | runners |
| `scripts/score.py`, `analyze.py`, `matrix.py`, `lsp_report.py`, `perf_report.py`, `families.py`, `repro_table.py`, `part1_summary.py` | scoring and tables |
| `fixtures/` | 583 generated fixtures + `manifest.json`, `mark.sh`, `mark.tcl`, `n-*.tcl` (non-code sinks), copies of the repros |
| `repros/` | minimal repros and `repros.json` (source, stdin, note) |
| `part1/` | audit-repro replay (`raw-*.json`, `part1-summary.md`, `regress-fixed.json`) |
| `results/cli-*.json`, `lsp*-*.json`, `perf-*.json`, `single-*.json` | raw CLI/LSP/timing results |
| `results/matrix.tsv` | per fixture: truth per release, base outcome, fixed outcome |
| `results/changes.tsv`, `tables.md`, `lsp-tables.md`, `fn-families.md`, `repro-table.md`, `perf-table.md` | derived tables |
| `results/corpus-*.json`, `corpus-files*.txt` | corpus differential (third-party files listed by path, not copied) |
