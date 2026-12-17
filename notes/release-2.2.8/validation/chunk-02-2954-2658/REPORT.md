# Chunk 02 validation: #3092 (#2954 W210 order/roles) and #3096 (#2658 C3 alias write), tcl-lsp 2.2.8

Validator: independent, read-only on product code. Nothing committed or pushed; nothing posted to GitHub.
All paths below are relative to `notes/release-2.2.8/validation/chunk-02-2954-2658/` (the steward commits).

## Verdicts

| PR | Verdict | Why |
|---|---|---|
| #3092 (b1051336, Refs #2954: C213, C220, C222) | **PARTIAL** | Every recorded receipt replays exactly on the fixed binary, and the 514-fixture adversarial suite shows 0 classification regressions vs e8bf0787 (47 improvements). But the PR introduces three new false-positive classes, all clean in e8bf0787 and fine under tclsh: N1 the index variable of an array-element by-name operand (`set key a; puts [incr cnt($key)]`) is reported unset (48 of 477 targeted fixtures); N2 a variable bound by `foreach`/`binary scan`/`regexp`/`scan` and read in a word next to a nested by-name writer such as `[incr n]` (`foreach a $l {puts [list $a [incr n]]}`) is reported unset; N3 a `chan event $s ... [info coroutine]` followed by a loop condition reading `$s`. On a 957-file real-code corpus (tcllib 2.0, Tcl/Tk 8.6 libraries, repo samples) the W210 count rises 344 -> 354 (14 new, 4 gone); the 12 new ones I checked were all absent at e8bf0787 and present at b1051336. Rebound-builtin handling (C220/C222) holds only at module level (E2); order tracking is not applied to several writers or inside expression bodies (E3). |
| #3096 (5327196f, #2658 C3) | **PASS (narrow)** | All 38 CLI/LSP comparisons and all 95 native controls replay exactly. Exact fixture and its controls behave as claimed: safe order clears, reverse/earlier-getter/mixed/other-frame/rebound-upvar/rebound-set/write-trace/protected controls keep W210. 0 regressions, exactly 3 improvements in my suite (all alias set-then-read forms). The recovery is extremely narrow (E1): it only fires when the proc body is `upvar` links followed directly by `puts [list [set alias N] $target]`. Any other preceding statement, host or writer keeps the false positive, including the brief's own top-level example (not inside a proc). |

Not regressions and not counted: #3083, #3084, #3098, #3099, #3102-#3106, #2290 (only fixture 179 `info exists a` nested in a substitution touches the #3083 class; it is excluded).

## Binaries

| Name | Path | Version | mtime (UTC) | Build |
|---|---|---|---|---|
| fixed CLI | `/home/user/rc/target/debug/tcl` | `tcl 2.2.7-670+g899dcbed` | 2026-12-17 19:11:53 | pre-built, untouched |
| fixed LSP | `/home/user/rc/target/debug/tcl-lsp-server` | same checkout `899dcbed` | 2026-12-17 19:11:53 | pre-built, untouched |
| base0 CLI | `/tmp/claude-0/s/252694261972/scratchpad/base0/target/debug/tcl` | `tcl 2.2.7-520+ge8bf0787` (before #3092 and #3096) | 2026-12-17 19:15:10 | built here in its own worktree with its own `CARGO_TARGET_DIR`, `agent-build-env.sh`, `.deps` copied from /home/user/rc |
| base1 CLI | `/tmp/claude-0/s/252694261972/scratchpad/base1/target/debug/tcl` | `tcl 2.2.7-570+gb1051336` (after #3092, before #3096) | 2026-12-17 19:17:57 | same |
| tclsh | `~/.local/bin/tclsh8.4 .. 9.1` | 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | n/a | stdin from /dev/null, 10 s cap |

sha256 (first 16): fixed tcl `099a52c8b43cda94`, fixed server `cae1d7e960c5535c`.
Baselines are CLI-only (no baseline LSP built). LSP driver: `tcl_probe.py lsp diagnostics --language-id <dialect> --settle` (the same client layer as `lsp_client.py`, same settled publish; the earlier receipts used it), one file per one-file workspace.

## Part 1: replay of recorded receipts on the fixed binary (all pass)

| Recorded claim | Replay | Result |
|---|---|---|
| #2954 pinned native controls: 340 outcomes (5 releases) | `notes/2954/chunk02-native/replay.py` on tclsh 8.4.20..9.1.0 | 340 runs, 0 mismatches, `results.tsv` byte-identical (`part1/native-2954/`) |
| #2954 280 CLI warning names (56 fixtures x 5 profiles) | `notes/2954/chunk02-product/replay.py --expect-head 899dcbed --batch-cli C213 --lsp-dialect tcl8.6` | 280/280 W210 names match (275 `match`, 5 `anchor-gap` = the documented C33 `a1.tcl` enclosing-command anchor at 1:15 vs 1:31); 0 suppressed W210; W211 focus 280/280 match (`part1/product-2954/`). The 280 verdict cells are cell-for-cell identical to the recorded `merged-b1051336/product/results.tsv` (0 differing cells) |
| 56 paired settled-LSP comparisons | same run, tcl8.6 | 56/56 `agree` CLI==LSP; LSP W210 verdict 55 match + 1 documented C33 anchor gap |
| 85 C213 source anchors | same run (C213: 85/85 CLI, 17/17 paired) | 85/85 |
| nested existence query controls (15 native + 15 CLI + 3 LSP) | `candidate-838ca484/nested-existence/replay.sh` | "15 pinned native cases, 15 fresh CLI cases and 3 settled Tcl 8.6 LSP cases matched" (`part1/nested-existence/`) |
| ordered unbind (34 CLI + 7 LSP) | `unbind-review/replay.py` | "34 fresh CLI comparisons and seven settled LSP comparisons match, with no suppressed W210" (`part1/ordered-unbind/`) |
| #2658 75 native runs + 20 computed-trace native runs = 95 | `notes/2658/chunk02-native/replay.py` + the 20-row `computed-trace/native.tsv` loop | 75/75 matched, `results.tsv` byte-identical; 20/20 exit codes and first error lines match (`part1/native-2658/`) |
| #2658 38 CLI/LSP comparisons (Tcl 8.6 and 9.0) | `notes/2960/chunk02-product/replay.py --issue 2658` | 38 rows, `results.tsv` byte-identical to recorded `candidate-results.tsv` (`part1/product-2658/`) |

Note: the recorded `replay.sh` scripts hard-code `/workspace/...` paths; I ran the underlying python replayers directly with `TCL_LSP_TCL_BIN_DIR=/root/.local/bin`. `/home/user/rc` stayed clean (`git status` empty).

## Part 2: adversarial suite

Scale: 257 snippets, 514 fixtures (`fx/`, each snippet at top level `-T` and wrapped in `proc p {} {...}; p` `-P`; ~2x the requested size because both frames were cheap to run). Generator `scripts/snippets.py`, `scripts/gen.py`. Plus a second targeted family of 477 proc-wrapped fixtures (`fx2/`, `scripts/gen_prior.py`: variables written by an earlier statement, then 53 command shapes with by-name operands/index substitutions in 9 host shapes).

Scoring (`scripts/score.py`), per dialect against the tclsh of the same release, file level, one candidate read per fixture:
TP = tclsh fails `can't read "X"` and CLI reports W210 on X; FN = tclsh fails and no W210 on X (the 4 `FN-wrongname` on 8.4 are counted in FN); TN = tclsh OK and no W210; FP = tclsh OK but W210; IND = tclsh error other than a read failure (8.4 lacks `lassign`, `dict`, `apply`, `{*}`..., plus one "variable is array" case).
tclsh 8.6 and 9.1 agree on all 514 fixtures (kind and variable).
CLI and settled LSP: all 514 fixtures on tcl8.6 and on tcl9.1: 0 differences in W210 count, name or position (`scripts/parity.py`).
Raw rows: `results/classification.tsv`; per-binary json `results/cli-*.json`, `results/lsp-*.json`, `results/oracle.json`, `results/scores.json`.

### Totals (all dialects, CLI)

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 101 | 173 | 72 | 104 | 64 |
| tcl8.4 | base1 | 141 | 184 | 61 | 64 | 64 |
| tcl8.4 | fixed | 141 | 187 | 58 | 64 | 64 |
| tcl8.5 | base0 | 94 | 212 | 80 | 116 | 12 |
| tcl8.5 | base1 | 129 | 224 | 68 | 81 | 12 |
| tcl8.5 | fixed | 129 | 227 | 65 | 81 | 12 |
| tcl8.6 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl8.6 | base1 | 131 | 230 | 68 | 83 | 2 |
| tcl8.6 | fixed | 131 | 233 | 65 | 83 | 2 |
| tcl9.0 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.0 | base1 | 131 | 230 | 68 | 83 | 2 |
| tcl9.0 | fixed | 131 | 233 | 65 | 83 | 2 |
| tcl9.1 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.1 | base1 | 131 | 230 | 68 | 83 | 2 |
| tcl9.1 | fixed | 131 | 233 | 65 | 83 | 2 |

### Per-category cells (TP/TN/FP/FN/IND), tcl8.6 (tcl9.1 identical; see `results/tables.md`)

Categories (cells: TP/TN/FP/FN/IND; base0 | base1 | fixed) (cells: TP/TN/FP/FN/IND; base0 | base1 | fixed)

| category | n | base0 | base1 | fixed |
|---|---:|---|---|---|
| same-command order, writers | 80 | 4/44/2/30/0 | 18/44/2/16/0 | 18/44/2/16/0 |
| quoting / words | 62 | 10/28/12/12/0 | 22/34/6/0/0 | 22/34/6/0/0 |
| arrays | 26 | 0/18/2/4/2 | 2/18/2/2/2 | 2/18/2/2/2 |
| expr | 34 | 2/24/0/8/0 | 2/24/0/8/0 | 2/24/0/8/0 |
| loops | 48 | 18/20/2/8/0 | 18/20/2/8/0 | 18/20/2/8/0 |
| if / switch | 42 | 15/19/5/3/0 | 15/19/5/3/0 | 15/19/5/3/0 |
| unset in between | 14 | 2/4/0/8/0 | 8/4/0/2/0 | 8/4/0/2/0 |
| info exists guards | 10 | 2/8/0/0/0 | 2/8/0/0/0 | 2/8/0/0/0 |
| traces | 12 | 1/7/1/3/0 | 1/7/1/3/0 | 1/7/1/3/0 |
| alias writes | 92 | 20/23/43/6/0 | 20/23/43/6/0 | 20/26/40/6/0 |
| rebound builtins | 50 | 4/6/8/32/0 | 5/10/4/31/0 | 5/10/4/31/0 |
| other frames | 44 | 18/17/5/4/0 | 18/19/3/4/0 | 18/19/3/4/0 |

Reading the tables: fixed vs base1 differs in exactly 3 fixtures on every dialect, all FP -> TN (#3096). base1 vs base0 differs in 47 fixtures on 8.5-9.1 (51 on 8.4), all improvements (#3092): TP rises by 14 in "same-command order" (`puts [list $x [set x 1]]` and the incr/append/lappend/dict set variants), 12 in "quoting / words", 6 in "unset in between" and 2 in arrays, plus FP -> TN for eval, index-var, and top-level rename/interp-alias forms. No fixture got worse in the 514-fixture suite on any dialect. The regression N1 below is outside what the first suite covered; it was found by the targeted second family.

### Second family (477 proc-wrapped fixtures, tclsh 8.6 == 9.1)

| binary | TN | FP | IND (tclsh error, not a read) |
|---|---:|---:|---:|
| base0 e8bf0787 | 424 | 0 | 53 |
| base1 b1051336 | 376 | 48 | 53 |
| fixed 899dcbed | 376 | 48 | 53 |

All 48 FP are new relative to e8bf0787 and identical on b1051336, so they come from #3092 and are not changed by #3096 or later commits. Detail (`results/family2.json`): shapes `set a($k) 1`, `incr a($k)`, `append a($k) x`, `lappend a($k) $v`, `set a(x$k) $v`, `set a($k$k) 1`, `set a([set k]) 1`, `incr a([set k])`, `lappend a($v) $k`, `append ::g($k) x`, `set ::g($k) 1`, `incr ::cnt($k)` in the hosts `puts [..]`, `puts [list [..] $k]`, `puts "[..] $v"`, `lappend res [..]` (4 hosts x 12 shapes). The same shapes in `set r [..]`, `return [..]`, `expr {[..]+0}`, `if {[..]}`, `foreach x [..]` are clear.

## Problems

Attribution key: "new in #3092" = clean on e8bf0787, wrong on b1051336 and fixed. "Exposed" = behaviour is wrong and in the neighbourhood of what the PR claims, but unchanged from e8bf0787 (the PR did not make it worse but did not cover it). "Older" = unchanged from e8bf0787, outside the PR claims. Every row below was checked by hand with the commands shown on tclsh 8.6.18 and 9.1.0 (identical), base0, base1, fixed, and the settled LSP on tcl8.6 and tcl9.1 for the headline cases (CLI == LSP). Minimal files are in `fx/min/<id>.tcl`; the full table of exact positions on every binary is `results/min-table.md`.

### New in #3092

**N1. Array-element by-name operand: index variable of an earlier statement reported unset (false positive).** Severity: medium-high, common idiom (`counts($key)`).

`fx/min/r01-idx-set-puts.tcl`
```tcl
set k 1
puts [set a($k) 1]
```
`tclsh8.6`/`tclsh9.1`: prints `1`, exit 0.
`tcl diag --dialect tcl8.6` (and tcl9.1):
- base0 (e8bf0787): no diagnostics.
- base1 (b1051336) and fixed (899dcbed): `2:13: warning W210 Variable 'k' is read before it is set`.
- settled LSP (fixed, tcl8.6 and tcl9.1): W210 at 0-based 1:12, same message.

`fx/min/r01b-idx-incr-proc.tcl` (realistic counter idiom)
```tcl
proc p {} {
    set key a
    puts [incr cnt($key)]
}
p
```
tclsh 8.6/9.1 prints `1`. base0: clean. base1 and fixed: `3:20: warning W210 Variable 'key' is read before it is set`. LSP 0-based 2:19.

Variants confirming scope (all `fx/min/r01*`): `lappend res [incr cnt($key)]` (3:27), `foreach key {a b} {puts [incr cnt($key)]}` (3:24), double-quoted `puts "[set a($k) 1]"` (2:14), `puts [incr ::cnt($key)]` (3:22), `puts [lappend a($k) $v]` reports both `k` (3:17) and `v` (3:21). Controls that stay clear: proc parameter as index (`r01f`), `return [incr cnt($key)]` (`r01g`), `set r [set a($k) 1]` (`r01h`), literal index `puts [set a(1) 1]` (`r01i`). It happens for any way the index variable was bound earlier in the same frame (set, incr, foreach, lassign, catch var, regexp var, if/else branches, for init, dict for), not for parameters.
Attribution: #3092 (b1051336). Likely area: the new ordered-read walk in `rust/tcl-compiler/src/analyser/diagnostics/dataflow/ordered_scripts.rs` handles an index substitution of a by-name operand against a host-local state that does not carry the enclosing frame's earlier writes (an ordinary `$a($k)` read in the same host does not trigger it). This is an inference from behaviour, not a code-level diagnosis.
Related older wrong-name variant: `proc p {} {set k 1; puts [list [set a($k) 1] $a($k)]}` is wrong on all three binaries (base0 names `a` at 3:30, base1/fixed name `k` at 3:23); tclsh prints `1 1`. Fixture `084-arr-idx-var-*`.


**N2. Variable bound by foreach / binary scan / regexp / scan, read next to a nested by-name writer, reported unset (false positive).** Severity: high (very common idiom; found in real tcllib code).

`fx/min/n02a-foreach-var-incr.tcl`
```tcl
proc p {l} {
    foreach a $l {
        puts [list $a [incr n]]
    }
}
p {x y}
```
tclsh 8.6/9.1: prints `x 1` / `y 2`. base0: no diagnostics. base1 and fixed: `3:20: warning W210 Variable 'a' is read before it is set`. Settled LSP tcl8.6 and tcl9.1: W210 at 0-based 2:19.
Same story (all `fx/min/n02*`, tclsh OK on 8.6 and 9.1, base0 clean, base1/fixed warn): `binary scan $b H32 hex; puts [list $hex [incr n]]` (3:16 `hex`), `scan $b %s hex; puts [list $hex [incr n]]` (3:16), `while {[regexp {(a)} $line -> start]} {set start [lindex $start 0]; break}` (3:27 `start`), and at global level `set all 0; foreach i $all {puts "x.[incr j] $i"}` (3:22 `i`).
Controls clear: variable bound by `set` (`n02f`), `foreach a {x y}` over a literal list (`n02g`), `gets`/`lassign`/`catch`/`regsub`/`array set`/`dict set` as the binder (hand-checked). The nested writer can also be `[set n 1]`; a non-writer such as `[string length x]` does not trigger it.
Attribution: #3092 (b1051336); identical on fixed.

**N3. `chan event` with a substituted script, then a loop condition that reads the channel variable.** `fx/min/n03-chan-event.tcl`
```tcl
proc p {} {
    set s [socket -async 127.0.0.1 9]
    chan event $s writable [info coroutine]
    while {[chan configure $s -connecting]} {
        update
    }
}
p
```
tclsh 8.6/9.1: exit 0, no output. base0: clean. base1/fixed: `4:28: warning W210 Variable 's' is read before it is set` (LSP 0-based 3:27, both dialects). Replacing `[info coroutine]` with `{}` clears it. This is the shape of tcllib `coroutine/coro_auto.tcl:351` and `coroutine/coroutine.tcl:417`. Attribution #3092.

### Real-code corpus differential (e8bf0787 vs 899dcbed, tcl8.6 dialect, W210 only)

Corpus list: `corpus-files-small.txt` (957 `.tcl` files <= 30 KB from tcllib-2.0/modules, tcl8.6.18/library, tk8.6.18/library and the repo `samples/`; 92 larger files skipped for time). Per-file json in `results/corpus-base0/`, `results/corpus-fixed/`; diff `results/corpus-diff.json`. No ground truth is available for these files, so I only report differences and hand-minimised the ones that I could.
W210 total 344 (base0) -> 354 (fixed): 14 new, 4 gone. The 4 gone (`doctools/mpformats/_common.tcl:292 args`, `processman/processman.tcl:112 err`, `:128 pid`, `:128 thispid`, all column 1) look like removed false positives but I did not verify them against tclsh.
The 14 new, with the repro they map to (all 12 I ran on base1 are absent at e8bf0787 and present at b1051336, so #3092):
- coroutine/coro_auto.tcl:351, coroutine/coroutine.tcl:417 (`while {[::chan configure $s -connecting]}` after `chan event $s writable [info coroutine]`): N3.
- csv/csv.tcl:529 (`set start [lindex $start 0]` after `regexp ... -> start end` in the while condition): N2 (`n02c`).
- dns/ip.tcl:527 (`binary scan $bin H32 hex` then `append r [string range $hex $n [incr n 3]]:`): N2 (`n02b`).
- sasl/ntlm.tcl:356 (`binary scan $key B* bin` then `append r [string range $bin $n [incr n 6]] 0`): N2.
- practcl/build/class/project/library.tcl:118 (`foreach {func header} $stubfuncts {puts $fout [list declare [incr functcount] $header]}`): N2 (`n02a`).
- stringprep/tools/gen_unicode_test.tcl:115 (`foreach i $all_tests {puts $f "...[incr j]... [lindex $test1($i) 5]"}`): N2 (`n02d`).
- Not minimised (standalone extracts stay clean; need the surrounding file): practcl/build/fileutil.tcl:162 (`while {[llength $queue]}` after `set queue $basedir`), tk8.6.18/library/ttk/ttk.tcl:61 (`set Q .; while {[llength $Q]}`), textutil/split.tcl:76-77 (`subStart`, `subEnd` bound by `foreach {a b} $submatch break`), devtools/testutilities.tcl:419 (`file join $script[set script {}]` after `set script [uplevel 1 ...]`), samples/tcl/09_long_code.tcl:185 (`regexp -indices -start $start -- $re $s m g1` in a while condition, `start` and `re`).

### Exposed (claimed area, not covered)

**E1. #3096 recovery is limited to the exact fixture shape.** Same `upvar 0 target alias; puts [list [set alias 7] $target]` shape, tclsh prints `7 7` every time, fixed still warns (identical on base0, base1) for each of:
- global frame, the brief's own example (`m01-alias-toplevel`): `upvar 0 target alias` / `puts [list [set alias 7] $target]` -> `2:26 W210 'target'`. Proc-wrapped version (`m01b`) is clear.
- any statement before or between link and host (`g01`, `g01b`, `g01c`, `g01d`): e.g. `proc q {} {set n 0; upvar 0 target alias; puts [list [set alias 7] $target]}; q` -> `4:30 W210 'target'`. A comment between is fine (`g02h`); statements after the host are fine.
- other hosts: `set r [list ...]`, `return [list ...]`, `lappend res [list ...]`, host inside `foreach`/`if` body, `puts [set alias 7]$target`, an intervening nested substitution `[string length x]` or `[incr n]` (`g02`, `g02b-h`), `puts "[set alias 7] $target"` (`m03`), `expr {[set alias 7] + $target}` (`m03b`), `if`/`while` conditions (`m03c/d`), `{*}` expansion (`m03e`), `eval {set alias 7}` (`m17`) and `uplevel 0 {set alias 7}` (fixture 186) writers.
- other writers: `incr alias`, `append alias`, `lappend alias`, `dict set alias`, `gets stdin alias` (`m02*`).
- other alias shapes: alias of alias (`m04`), alias to an array element `upvar 0 a(k) el` (`m04b`), two aliases of one target (`m04c`).
- protected body `catch {set alias 7}` still warns (m16); the PR says protected bodies retain warnings, but tclsh prints `7 7` here (the PR's native protected-body control has a different shape and does fail). Intentional conservatism, noted for completeness.
All of these are FPs, none is a regression; the PR only added the narrow case. The design contract in `notes/2658/current-owner-contract.md` calls this a first slice, so treat as scope, but users will not get the benefit in a proc that has any other statement before the host.

**E2. #3092 rebound builtins (C220/C222) resolved only at module level, not inside a proc body.** `m06-rename-in-proc`:
```tcl
proc p {} {
    rename set myset
    puts [list [myset x 1] $x]
}
p
```
tclsh 8.6/9.1 prints `1 1`. base0, base1, fixed all: `3:28: warning W210 Variable 'x' is read before it is set`. The top-level twin (`m06b`: `rename set myset` / `puts [list [myset x 1] $x]`) was fixed by #3092 (base0 `2:24`, base1/fixed clean). Same split for `rename incr`, `interp alias {} mys {} set` (`m06c`, `fx/222..230-*-P`). Not a regression; incomplete relative to "rebound name must not be treated as the builtin setter".

**E3. #3092 source-order claims do not cover every writer or any in-expression order.** All FN (tclsh fails `can't read "x"`, no W210), identical on base0/base1/fixed:
- writers other than set/incr/append/lappend/dict set, read earlier in the same command (`m07*`): `puts [list $x [gets stdin x]]`, `[regexp a a x]`, `[lassign {1 2} p x]`, `[catch {error e} x]`, `puts [list $x(k) [array set x {k 1}]]`. The control `puts [list $x [set x 1]]` warns on base1/fixed (`1:12`) but not base0. Probably writers outside the order walk are treated as setting `x` regardless of position.
- read before write inside one expression or loop condition (`m08*`): `while {$z && [set z 1]} {}`, `while {$k < 2 || [set k 1]} {}`, `expr {$x + [set x 1]}`, `if {$x && [set x 1]} {}`, `expr {$x ? [set x 1] : 0}`, `foreach v [list $k [set k 1]] {}`. The PR text says order is followed within "frozen-loop expressions"; the write-then-read direction is right (`while {[incr i] < 3 && $i} {}` clear, `m08g`) but the read-before-write direction is silent.
- reads that become errors via traces: `trace add variable x write _clr` (unsets) then `puts [list [set x 7] $x]` -> no W210 (`m14`); `unset` through the target of an alias (`178`).
Not regressions.

### Older (unchanged from e8bf0787)

- O1 Nested writer bodies not understood: `puts [list [foreach x {1 2} {}] $x]`, `[if 1 {set x 1}]`, `[subst {[set x 1]}]`, `[eval set x 1]`, `[time {set x 1}]` all FP (`m09*`); `[interp eval {} {set x 1}]` and `[uplevel #0 {set x 1}]` at global level FP (`m10`).
- O2 Statement-level by-name reads of unset variables silent: `dict with x {}`, `dict update x k v {}`, `lset x 0 a` (`m11*`). Note `dict with with {}` nested in a substitution does warn on fixed/base1 (`fx/min/o2b-dictwith-nested-read.tcl`: `proc p {} {puts [list [set x 1] [dict with with {}]]}; p`, base0 clean, base1/fixed `1:44 W210 'with'`, tclsh `can't read "with"`), so the surface is inconsistent.
- O3 Rebound builtin as user proc: `proc set {args} {return 7}` / `puts [list [set x 1] $x]` -> no W210 though tclsh fails (`m12`, `m12b`; 31 FN in category "rebound builtins"). Conservative unknown-call treatment.
- O4 `set x 1; trace add variable x unset {apply {args {set ::x 2}}}; unset x; puts $x` top-level FP (`m13`) and `108 while-body-guarded` flow-sensitive FP; frames: `proc w {} {global x; set x 1}` + `puts [list [w] $x]` inside a proc FN.
- O5 `foreach x ...` loop variable read after a nested foreach in the same command FP (`m09`).

## Evidence of absence of other regressions

- 514-fixture suite: 0 classification regressions base0 -> base1 -> fixed on all five dialects (counts above).
- 477-fixture second family: only N1. N2 and N3 were found afterwards by the real-code corpus differential and are not exercised by the 514-fixture suite (it never binds the variable with foreach/binary scan/regexp/scan before a host with a nested writer), so "0 regressions" above is a statement about those fixtures only.
- Controls the PRs claim and my extra controls that held on fixed and behaved correctly: write trace unsets target (TP), rebound `upvar` (TP), renamed `upvar` (TN), rebound `set` after alias (TP), reverse order, other-frame (`upvar 1`/`#0` with local read), mixed read of an unrelated name, redefined alias, conditional writers (`[if 0 {set alias 7}]`, `[expr {0 ? [set alias 7] : 1}]`, `[switch x {a {set alias 7}}]`, `[catch {error e; set alias 7}]`, `[while 0 ...]`, `[foreach i {} ...]`, `[subst -nocommands ...]`, `[list {[set alias 7]}]`) all still warn (no unsound suppression).

## Files

- `fx/` 514 main fixtures (`NNN-id-{T,P,R}.tcl`), `fx/min/` 83 minimal repros (id = file name; exact outputs on every binary in `results/min-table.md`), `fx2/` 477 second-family fixtures, `manifest*.txt`.
- `scripts/`: `snippets.py` + `gen.py` (main suite), `gen_prior.py` + `run_family2.py` (second family), `run_oracle.py` (tclsh 8.4-9.1), `run_cli.py` (CLI, all dialects, 3 binaries), `run_lsp.py` (settled LSP), `score.py`, `tables.py`, `parity.py`, `min_cases.py` + `run_min.py`, `corpus_one.sh`.
- `results/`: `oracle.json`, `cli-{base0,base1,fixed}.json`, `lsp-tcl8.6.json`, `lsp-tcl9.1.json`, `scores.json`, `classification.tsv`, `tables.md`, `family2.json`, `min-table.md`, `corpus-*`.
- `part1/`: replay receipts for Part 1.
- Not done: baseline LSP servers (CLI only on base0/base1); 92 large corpus files; the 6 unminimised corpus instances; no code-level root-causing beyond what is stated as inference.
