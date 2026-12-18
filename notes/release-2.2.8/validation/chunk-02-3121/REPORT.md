# Chunk 02 validation: #3130 (#3121 C293, #3122 C294, #3123 C295, W210 "read before set"), tcl-lsp 2.2.8

Validator: independent, read-only on product code. Nothing committed, pushed, filed or commented. All paths are relative to
`notes/release-2.2.8/validation/chunk-02-3121/` unless absolute. Positions are labelled: **CLI = 1-based line:col, LSP = 0-based line:col**.

## Verdict: PARTIAL

The three claimed false-positive classes are gone and the recorded receipts all replay, but #3130 loses a class of true warnings and adds one new false positive.

- **Claim verified.** Every Part 1 replay matches: 150 CLI/settled-LSP pairs, 150 + 340 + 75 + 20 + 305 pinned executions, 280 + 56 + 85 + 38 + 305 recorded product rows, all 477 generated cases clear, all 7 Tcllib sites clear. On the 658 new fixtures and the two previous suites fixed has **0 false positives in every "should stay clear" class** (base: 146 FP at tcl8.6 in the new A/B/C groups, 48 in the 477 family, 19 of 46 in the extra family; the 514 suite gains 2 FP-to-TN fixtures and loses nothing). Of the 14 W210s that #3092 added to the real-code corpus, 12 are gone and 2 remain (`textutil/split.tcl`, E2).
- **New with #3130 (2).** N1 (lost true warning): a genuine "read before the binding, first loop iteration" warning is lost whenever the command contains an array-element by-name writer (`puts [incr a($k)]` ... `set k 1` later in the same loop). Clean-and-correct on base and on the pre-#3092 reference, silent on fixed, tclsh fails. 10 of 154 must-warn fixtures at tcl8.6 (6 at tcl8.4, 3 per 204-fixture subset on 8.5/9.0/9.1), CLI == settled LSP. N2 (new false positive): `W210 g1` for a regexp-bound variable read in a `while` body when the file also contains an `interp alias` (found in `samples/tcl/09_long_code.tcl:186`; clean on base and base0).
- **Exposed, unchanged (3).** The same regexp-in-`while` shape is still a false positive when the file contains `trace add variable` or `namespace ensemble create` (present on base, clean on pre-#3092); `foreach {a b} $list break` after a `regexp ... match submatch` while condition (textutil/split.tcl:76-77) is still a false positive; and `puts [list [incr cnt($key)] $x]` with `$x` never set is silent on fixed and base although the pre-#3092 build warned correctly.
- **Older (2).** `switch -- $unset {...}` is not analysed on any build; a read inside a `[expr {...}]` array index after `unset` is silent on every build (probably #3126 territory, steward to dedupe).

Known issues excluded and not counted: #3083, #3084, #3099, #3106, #3118, #3124, #3125, #3126, #2290 (see the overlap note under Problems).

## Binaries

| Role | Path | Version | mtime (UTC) | sha256 (first 16) |
|---|---|---|---|---|
| fixed CLI | `/home/user/rc2/target/debug/tcl` | `tcl 2.2.7-711+ged81f841` | 2026-12-17 23:39:40 | `1ece96e947de14b5` |
| fixed LSP | `/home/user/rc2/target/debug/tcl-lsp-server` | same checkout `ed81f841` (`/home/user/rc2` HEAD `ed81f841d2ff...`, clean) | 2026-12-17 23:39:40 | |
| base CLI ("base", after #3092 and #3096, before #3130) | `/home/user/rc/target/debug/tcl` | `tcl 2.2.7-687+g504254ba` | 2026-12-17 21:19:23 | `9815d181793e3223` |
| base LSP | `/home/user/rc/target/debug/tcl-lsp-server` | `504254ba` | 2026-12-17 21:19:23 | |
| pre-#3092 reference ("base0", CLI only) | `/tmp/claude-0/s/252694261972/scratchpad/keep/base0/tcl` | `tcl 2.2.7-520+ge8bf0787` | 2026-12-17 22:22:36 | `2a3cf381332361ce` |
| tclsh | `~/.local/bin/tclsh8.4 .. 9.1` | 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | | stdin from /dev/null, 10 s cap |

`504254ba` also lacks #3119, #3127 and #3129 (shimmer phis, registry rows, issue reports). Nothing in this validation suggests any of them touches W210: every base-to-fixed difference below is in the ordered-read/W210 paths named by #3130 (`ordered_scripts.rs`, `read_verdict.rs`), so I attribute them to #3130. Binaries were not modified or rebuilt; the pinned `rc`, `rc2` and base0 directories stayed read-only (`git -C /home/user/rc2 status` clean).

LSP: `tcl_probe.py lsp diagnostics --settle` (one-file workspace per fixture, `--language-id <dialect>`), 0-based. CLI: `tcl diag --dialect <dialect> --json`, 1-based.

## Part 1: replay of chunk 02's receipts on fixed

All replays ran on `ed81f841` (`/home/user/rc2`), CLI with `--require-fresh` where the replay driver supports it, LSP settled. Sources are the steward's archived drivers and receipts in `/home/user/audit/notes/3121/chunk02-restart/merged-ed81f841d2/` (read-only); the `/tmp/tcl02-*` fixture directories no longer exist, so I rebuilt them from the original notes (see `scripts/replay_pairs.py`, `part1/fx3113/`), and the replay of every row compares against the archived TSV, so a wrong fixture would have shown as a mismatch.

| Claim | How replayed | Result |
|---|---|---|
| #3121/#3122/#3123: 150 CLI/settled-LSP pairs (30 fixtures x 5 dialects) | `scripts/replay_pairs.py flat part1/fx3113/min .../min-product.tsv` (fresh binary check, settled) | **150/150** rows equal `min-product.tsv`; CLI == LSP on **150/150**; includes the removed-warning assertions (13 cases) and the retained anchors `idx_before_write k 1:13`, `idx_same_command_write k 1:12`, `read_before_writer a 2:16`, `regexp_after_branch start 2:67`, `regexp_other_missing other 3:27`, `regexp_rebound_control start 6:27`, `channel_opaque_missing_control s 4:28` (LSP 3:27) |
| 150 pinned executions, tclsh 8.4.20 .. 9.1.0 | `scripts/native_replay.py` | **150/150** (exit code and stdout) identical to `new-native.json` |
| all 477 generated cases clear | `scripts/suite.py fx2` (CLI), same files as the previous validator's `fx2/` | fixed: **0 W210 in 477/477** on tcl8.4, 8.5, 8.6, 9.1 (tcl9.0 not run, see Limitations). base: 60 W210 on 8.5/8.6/9.1 (64 on 8.4); base0: 0. The 53 IND are tclsh errors that are not read failures, same on every binary |
| 7 reported Tcllib sites clear | direct `tcl diag --dialect tcl8.6` on the 7 files (`results/tcllib7.json`) | **7/7 clear** on fixed (coro_auto:351 `s`, coroutine:417 `s`, csv:529 `start`, ip:527 `hex`, ntlm:356 `bin`, library:118 `header`, gen_unicode_test:115 `i`); base: 7/7 present; base0: 7/7 clear. Unchanged on all three: csv.tcl 8 other W210 (195, 209, 279, 293, 632 x2, 737 x2), gen_unicode_test `test1` 115 and `test` 119 |
| #3092: 280 CLI rows, 56 settled LSP pairs, all 85 C213 anchors | `/home/user/audit/notes/2954/chunk02-product/replay.py` (`--expect-head ed81f841`, 6 batched CLI findings, LSP on tcl8.6) and the steward's own signature compare (`part1/3092/`) | **280/280** rows signature-identical to `3092-product.tsv` (275 match, 5 `anchor-gap` = the documented C33 `a1.tcl` coarse anchor, LSP 1 of 56); **56/56** paired `agree`; **85/85** C213 anchors; 0 suppressed W210; W211 focus 280/280 |
| #3092: 340 pinned outcomes | `notes/2954/chunk02-native/replay.py` | **340/340**, 0 mismatches, `results.tsv` byte-identical (`part1/native-3092/`) |
| #3096: 38 pairs | `notes/2960/chunk02-product/replay.py --issue 2658` (tcl8.6, tcl9.0) | **38/38**, `results.tsv` byte-identical to the archived `candidate-results.tsv` and to `3096-product.tsv` |
| #3096: 95 pinned outcomes | `notes/2658/chunk02-native/replay.py` (75) + 20 computed-trace runs | **75/75** byte-identical, **20/20** exit code and first error line |
| #3113: 305 product pairs (100 recorded #3066 + 135 tcltest + 10 array + 60 scalar) | `scripts/replay_pairs.py` per group | **100/100, 135/135, 10/10, 60/60**, receipts equal, CLI == LSP on all 305 |
| #3113: 305 pinned outcomes | `scripts/native_replay.py` | **305/305** identical to `3113-native.json` |

Not replayed: CI itself (eight required checks, run 50177347344) and the two local gates. The binaries replayed are the Linux build of the same commit, so they are not byte-comparable with the archived macOS hashes in `binary-sha256.txt`.

## Part 2: adversarial testing

Classification (as the previous validator): per dialect against the **same-release tclsh** (stdin /dev/null, 10 s). TP = tclsh fails `can't read "X"` and the CLI reports W210 on X; TN = tclsh OK and no W210; FP = tclsh OK but W210; FN = tclsh fails on X and no W210 on X (wrong-name warnings count as FN); IND = tclsh error that is not a read failure. File level, batched CLI runs, `--json`. Raw: `results/<suite>-oracle.json`, `results/<suite>-cli-{fixed,base,base0}.json`, `results/<suite>-scores.json`, per-fixture changes `results/<suite>-changes.tsv`, summaries `results/<suite>-summary.md`.

### Totals

| Suite | Fixtures | Dialects run | Fixed false positives | Base false positives | Base to fixed: FP to TN | Base to fixed: TP to FN (lost true warning) |
|---|---:|---|---:|---:|---:|---:|
| `fx` previous 514-fixture suite | 514 | 8.4 8.5 8.6 9.0 9.1 | 56 / 63 / 63 / 63 / 63 (all pre-existing) | 58 / 65 / 65 / 65 / 65 | 2 per dialect (fx 084 T and P) | 0 |
| `fx2` previous 477-fixture family | 477 | 8.4 8.5 8.6 9.1 | **0** | 48 (60 W210) | 48 per dialect (192 total) | 0 |
| `fx3` new boundary fixtures (A idx, B binder, C chan; clear and warn) | 612 | 8.4, 8.6 full; 8.5, 9.0, 9.1 on a fixed 204-fixture subset (every third) | **0** | 80 (8.4), 146 (8.6), 30 per subset dialect | 80 (8.4), 146 (8.6), 30 x3 | **6 (8.4), 10 (8.6), 3 x3 (subset)** |
| `fx4` extra shapes (loops, hosts, binders, chan) | 46 | 8.6 | **0** | 19 | 19 | 0 |
| min repros (`min/`) | 53 | 8.4, 8.6, 9.1 | see Problems | | | |
| settled LSP subset (`lspfx`, `lspmin`) | 46 + 10 | 8.6 and 9.1 (fixed), 8.6 (base) | | | | CLI == LSP on **178/178** (46 fixtures x {8.6 fixed, 9.1 fixed, 8.6 base} + 10 min repros x 4) |

Fixture count: 514 + 477 + 612 + 46 = 1649 fixtures; **658 of them are new (612 + 46)** and 53 more are minimised repros. All 5 dialects were run for `fx`; for `fx2` tcl9.0 was not run (see Limitations).

#### fx (514), TP/TN/FP/FN/IND per dialect

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 101 | 173 | 72 | 104 | 64 |
| tcl8.4 | base | 141 | 187 | 58 | 64 | 64 |
| tcl8.4 | fixed | 141 | 189 | 56 | 64 | 64 |
| tcl8.5 | base0 | 94 | 212 | 80 | 116 | 12 |
| tcl8.5 | base | 129 | 227 | 65 | 81 | 12 |
| tcl8.5 | fixed | 129 | 229 | 63 | 81 | 12 |
| tcl8.6 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl8.6 | base | 131 | 233 | 65 | 83 | 2 |
| tcl8.6 | fixed | 131 | 235 | 63 | 83 | 2 |
| tcl9.0 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.0 | base | 131 | 233 | 65 | 83 | 2 |
| tcl9.0 | fixed | 131 | 235 | 63 | 83 | 2 |
| tcl9.1 | base0 | 96 | 218 | 80 | 118 | 2 |
| tcl9.1 | base | 131 | 233 | 65 | 83 | 2 |
| tcl9.1 | fixed | 131 | 235 | 63 | 83 | 2 |


Base to fixed changes in `fx` (`results/fx-changes.tsv`, pair `base->fixed`): exactly **2 fixtures per dialect changed class, both FP to TN**: `084-arr-idx-var-T` and `084-arr-idx-var-P` (`set k 1; puts [list [set a($k) 1] $a($k)]`, 1:21 etc. now clear). No TP lost, nothing worsened, W210 sets identical elsewhere. (base0 to fixed: 170 FN to TP, 10 FN-wrongname to TP, 84 FP to TN, i.e. #3092 and #3096 as the previous validation found.)

#### fx2 (477), TP/TN/FP/FN/IND per dialect

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 0 | 364 | 0 | 9 | 104 |
| tcl8.4 | base | 0 | 316 | 48 | 9 | 104 |
| tcl8.4 | fixed | 0 | 364 | 0 | 9 | 104 |
| tcl8.5 | base0 | 0 | 417 | 0 | 0 | 60 |
| tcl8.5 | base | 0 | 369 | 48 | 0 | 60 |
| tcl8.5 | fixed | 0 | 417 | 0 | 0 | 60 |
| tcl8.6 | base0 | 0 | 424 | 0 | 0 | 53 |
| tcl8.6 | base | 0 | 376 | 48 | 0 | 53 |
| tcl8.6 | fixed | 0 | 424 | 0 | 0 | 53 |
| tcl9.1 | base0 | 0 | 424 | 0 | 0 | 53 |
| tcl9.1 | base | 0 | 376 | 48 | 0 | 53 |
| tcl9.1 | fixed | 0 | 424 | 0 | 0 | 53 |

Classification changes (count over all dialect x fixture):

Base to fixed: **192 FP to TN (48 per dialect x 4)** and 4 FN-wrongname to FN (tcl8.4 only: base reported a wrong name, fixed reports none, tclsh 8.4 fails on `incr` of an unset variable first). 0 classes worsened. Fixed equals base0 on every fixture and dialect.

#### fx3 (612 new fixtures)

Generator `scripts/gen_new.py` (groups below); each fixture is a proc-wrapped (or top-level) snippet; `manifest.tsv` says which should stay clear or must warn. tclsh 8.6 agrees with the intent on 609/612 (3 IND: `gets` into an empty string used as an `expr` operand, `A0082`-`A0084`).

- `A-idx-clear` (189): array-element index variable bound by set / foreach / lassign / gets / regexp / scan / upvar / global / proc parameter; 7 nested by-name writers (`set a($k)`, `incr`, `append`, `lappend`, `dict set`, multi-level `a($k,$j)`, `a([expr {$k+1}])`); hosts `puts`, double-quoted, plus one rotating host from `puts [list ...]`, `lappend`, `return`, `expr`, `if`, `while`, `switch`.
- `A-idx-top-clear` (63): the same writers x 9 hosts at top level.
- `B-binder-clear` (126): variable bound by foreach / lassign / regexp / scan / binary scan / gets / parameter and read next to a nested `append`, `lappend`, `dict set`, `set`, `gets`, `incr cnt($key)` in `puts [list]`, double-quoted and a rotating host.
- `C-chan-clear` (80): `chan event` / `fileevent` with `[info coroutine]`, `[list cb $s]`, `[namespace code ..]`, braced, `[incr n]`, `[string trim ..]`, `[join ..]` scripts, channel bound by set / lassign / foreach / parameter, loops `while`/`for`/`if` on `eof`.
- `A-idx-warn` (70), `B-binder-warn` (60), `C-chan-warn` (24): same shapes where the variable is never set, set only after the read, bound by a foreach in another proc, unset before the read, or read in the first loop iteration before the in-loop binding.

### fx3 by group, tcl8.6 (TP/TN/FP/FN/IND)

| group | n | base0 | base | fixed |
|---|---:|---|---|---|
| A-idx-clear | 189 | 0/186/0/0/3 | 0/90/96/0/3 | 0/186/0/0/3 |
| A-idx-top-clear | 63 | 0/63/0/0/0 | 0/35/28/0/0 | 0/63/0/0/0 |
| A-idx-warn | 70 | 64/0/0/6/0 | 64/0/0/6/0 | 55/0/0/15/0 |
| B-binder-clear | 126 | 0/126/0/0/0 | 0/110/16/0/0 | 0/126/0/0/0 |
| B-binder-warn | 60 | 60/0/0/0/0 | 59/0/0/1/0 | 58/0/0/2/0 |
| C-chan-clear | 80 | 0/80/0/0/0 | 0/74/6/0/0 | 0/80/0/0/0 |
| C-chan-warn | 24 | 24/0/0/0/0 | 24/0/0/0/0 | 24/0/0/0/0 |

tcl8.4 and tcl8.6 on all 612:

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.4 | base0 | 132 | 252 | 0 | 68 | 160 |
| tcl8.4 | base | 132 | 172 | 80 | 68 | 160 |
| tcl8.4 | fixed | 126 | 252 | 0 | 74 | 160 |
| tcl8.6 | base0 | 148 | 455 | 0 | 6 | 3 |
| tcl8.6 | base | 147 | 309 | 146 | 7 | 3 |
| tcl8.6 | fixed | 137 | 455 | 0 | 17 | 3 |

tcl8.5, tcl9.0, tcl9.1 on the 204-fixture subset `fx3s/` (every third fixture of `fx3`):

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.5 | base0 | 52 | 141 | 0 | 0 | 11 |
| tcl8.5 | base | 51 | 111 | 30 | 1 | 11 |
| tcl8.5 | fixed | 48 | 141 | 0 | 4 | 11 |
| tcl9.0 | base0 | 52 | 151 | 0 | 0 | 1 |
| tcl9.0 | base | 51 | 121 | 30 | 1 | 1 |
| tcl9.0 | fixed | 48 | 151 | 0 | 4 | 1 |
| tcl9.1 | base0 | 52 | 151 | 0 | 0 | 1 |
| tcl9.1 | base | 51 | 121 | 30 | 1 | 1 |
| tcl9.1 | fixed | 48 | 151 | 0 | 4 | 1 |


(In tcl8.4 `lassign`, `dict`, `chan` do not exist, so many 8.4 rows are IND/FN for every binary; compare binaries, not absolute counts.)

Base to fixed changes in `fx3` (all dialects): every "should stay clear" fixture is clear on fixed (458 of 458 at 8.6, apart from the 3 IND); **every FP to TN** (146 at 8.6); **25 true warnings lost** (`results/new-with-3130-lost-true-warnings.tsv`, 10 at 8.6, 6 at 8.4, 3 on each subset dialect) all one problem (N1 below); 1 FN-wrongname to FN (`X0472`, E2 below).

#### fx4 (46 extra shapes, tcl8.6)

Hosts `while`/`for` conditions, `foreach`, `format`, `string map`, `catch`, `eval`, `expr`, `namespace eval`, `upvar`/`global` arrays, `foreach {x y}`/`foreach x .. y ..`, `scan`, `lassign`, `binary scan`, `regexp` with and without `if` guards, `switch -regexp -matchvar`, `gets` loops, `chan event`, coroutine channel loop, and unset-variable controls.

| dialect | binary | TP | TN | FP | FN | IND |
|---|---|---:|---:|---:|---:|---:|
| tcl8.6 | base0 | 9 | 35 | 2 | 0 | 0 |
| tcl8.6 | base | 9 | 18 | 19 | 0 | 0 |
| tcl8.6 | fixed | 9 | 37 | 0 | 0 | 0 |

Classification changes (count over all dialect x fixture):

Fixed: 9 TP, 37 TN, 0 FP (base 19 FP, base0 2 FP); the 9 true warnings (unmatched regexp, `foreach x {}`, plain unset variables) are identical on all three binaries.

#### Settled LSP subset

`lspfx` (46 fixtures: the 6 issue repros, loop-first repros `l1`-`l5`, and one fixture per binder/writer group, 9 must-warn fixtures, `T`, `C` and `Y` groups) on the fixed server at tcl8.6 and tcl9.1 and on the base server at tcl8.6, and `lspmin` (10 minimised problem repros) on fixed and base at tcl8.6 and tcl9.1. Every document published `settled`; **0 of 178 comparisons differ** (46 x 3 + 10 x 4) from the CLI in count, name or position (`scripts/lsp_compare.py`, `results/lsp-compare-*.json`). 9 `fixed` and 1 `base` documents needed retries because the harness's fixed 15 s settle window expired on the loaded host (`results/lspfxr-*`); the retried publishes were also `settled`.

## Problems

Attribution: **New with #3130** = clean (correct) on base `504254ba`, wrong on fixed, and tclsh agrees with base. **Exposed** = wrong in the neighbourhood of what #3130 claims, but the same on base (so unchanged by #3130). **Older** = unchanged from the pre-#3092 build as well, outside the claim. Every row was run on tclsh 8.4-9.1, CLI on tcl8.4, tcl8.6 and tcl9.1 on all three binaries (`min/TABLE.md` has every cell; minimal sources are in `min/`), and the headline ones on the settled LSP (tcl8.6 and tcl9.1). None of these is, as far as I can tell, one of the excluded issues (#3083, #3084, #3099, #3106, #3118, #3124, #3125, #3126, #2290). Possible overlap for the steward to dedupe: O1 and O2 (and E3) are false negatives of the kind #3126 ("read-before-write missed for some writers and inside expressions") describes; E1 and N2 sit near #3099/#3084 (an unrelated construct elsewhere in the file changes the verdict) but I did not confirm they share a cause.

### New with #3130

**N1. A genuine "read before the in-loop binding, first iteration" warning is lost when the command also contains an array-element by-name writer.** Severity: medium-low (false negative; the bug it hides is a real runtime error on iteration one). Mechanism (inferred, not root-caused): the loop-carried binding is now treated as reaching the first-iteration read, which also clears `l11` (see below).

`min/l1-loop-first-idx.tcl`
```tcl
proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts [incr a($k)]
        set k 1
    }
}
p
```
- tclsh 8.4, 8.5, 8.6, 9.0, 9.1: `can't read "k": no such variable` (line 3, `incr a($k)`), exit 1.
- CLI tcl8.6/tcl8.4/tcl9.1: **base** `3:22 W210 Variable 'k' is read before it is set`; **base0** same `3:22`; **fixed** no W210.
- Settled LSP (0-based), tcl8.6 and tcl9.1: **base** `2:21 k`; **fixed** none. (CLI == LSP.)

Same loss, other shapes (all in `min/`, tclsh fails on all five releases unless noted; CLI 1-based positions, LSP 0-based = line-1:col-1):
- `l5-loop-first-idx-set` (`while`, `puts [set a($k) 1]`): base/base0 `4:21 k`, fixed none; LSP base `3:20`.
- `l6-loop-first-binder-incrarr` (`puts [list $x [incr cnt($key)]]` before `set x 1`, `key` set before the loop): base0 `4:20 x`, base `4:20 x, 4:33 key`, fixed none; LSP base `3:19 x, 3:32 key`, fixed none.
- `l9-foreach-loop-first`, `l10-toplevel-loop-first`, `l12-loop-first-append` (`append a($k) x`): base/base0 warn `k` (3:22, 2:18, 3:24), fixed none.
- In `fx3`: `W0309 W0311 W0313 W0315 W0316 W0317 W0318 W0319 W0321 X0507` at tcl8.6 (set/incr/append/lappend/dict set/multi-level/`[expr]` index writers, 8 binders), 6 of them at tcl8.4 (no `lassign`), 3 per dialect on the 204-fixture subset: `results/new-with-3130-lost-true-warnings.tsv`.
- Controls that still warn on fixed: `l2` (plain `puts $k`), `l3`/`l13`/`l14` (`[incr n]` nested writer with a scalar binder), `l4` (nested `[set t 1]`), `l15` (`[incr a(1)]`, array writer with a literal index), `l7` (no loop), `e5`. So the loss needs the array-element writer *and* the unbound read to be the index variable or a sibling word of that writer.
- Side effect that is a gain, same cause: `l11-second-iter-only-read` (`if {$it > 0} {puts [incr a($k)]}; set k 1`, tclsh 8.5+ OK, 8.4 fails on `incr` of the missing element) was a false positive `3:36 k` on base and base0 and is now clear.

**N2. New false positive: a regexp-bound variable read in the `while` body is reported unset when the file also contains an `interp alias`.** Severity: medium (real-code hit). Clean on base and on base0 for `g1`.

`min/g21-while-regexp-with-interp-alias.tcl`
```tcl
proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
set i [interp create]
interp alias $i add {} ::regexDemo
regexDemo aaa
```
- tclsh 8.4, 8.5, 8.6, 9.0, 9.1: prints `a`, exit 0.
- CLI tcl8.4, tcl8.6, tcl9.1: **fixed** `3:14 W210 Variable 'g1' is read before it is set`; **base** none; **base0** none. Settled LSP tcl8.6 and tcl9.1 (0-based): fixed `2:13 g1`; base none.
- Real-code hit: `/home/user/rc/samples/tcl/09_long_code.tcl` `186:21 g1` (`lassign $g1 a b` in `regexDemo`'s loop body; the regexp is `regexp -indices -start $start -- $re $s m g1` in the `while` condition). The file also has `interp alias $i add {} ::api::add` (line 379) in another namespace. Bisecting: lines 180-215 (`::text`) plus any one of the `::api` (265-287, `trace add variable`, `namespace ensemble create`), `::co` (344-372, `rename`) or `::sandbox` (375-390, `interp alias`) blocks reproduces it; `::text` alone is clean. Appending one `trace add variable` or `namespace ensemble create` line to a 7-line extract reproduces the same base/fixed pattern (`min/g15-t1-trace-add.tcl`, `g15-t3-ensemble.tcl`: base `3:36 start`, fixed `4:17 g1`, base0 none). base reports `185:40 start` and `185:50 re` for the real file (the #3121-era false positives) and not `g1`; fixed reports only `186:21 g1`.
- With `interp alias` alone `g1` is a new warning on fixed; with `trace add variable` or `namespace ensemble create` the same warning is on base too (E1), so the file-level trigger set differs between base and fixed.

### Exposed (claimed area, unchanged by #3130)

**E1. Regexp-bound variable read in the `while` body is still a false positive when the file also has `trace add variable` or `namespace ensemble create`** (the #3122 shape; introduced by #3092). Clean on base0.

`min/g22-while-regexp-with-trace-add.tcl`
```tcl
proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
set calls 0
trace add variable calls write {apply {args {}}}
regexDemo aaa
```
- tclsh 8.4-9.1: prints `a`, exit 0.
- CLI tcl8.4, tcl8.6, tcl9.1: **base** `3:14 W210 'g1'`, **fixed** `3:14 W210 'g1'`, **base0** none. LSP tcl8.6/9.1 (0-based) base and fixed `2:13 g1`.
- `g23-while-regexp-with-ensemble` identical on tcl8.6/9.1 (`namespace ensemble create -command math -map [dict create add add]`; tclsh 8.4 has no `dict`/ensembles so the script fails there for an unrelated reason, 8.5+ prints `a`; the 8.4 dialect is clean for g23).
- The plain `g1-while-regexp-plain` and `g4` (`-indices -start`) forms, with nothing else in the file, are cleared by #3130 (base `3:14`/`4:14`, fixed none).

**E2. `foreach {a b} $list break` after a regexp in a `while` condition: bound variables reported unset** (corpus `tcllib-2.0/modules/textutil/split.tcl:76:13 subStart`, `:77:55 subEnd`; introduced by #3092, present on base and fixed, base0 clean).

`min/s1-split-foreach-break.tcl`
```tcl
proc p {str re} {
    set start 0
    while {[regexp -start $start -indices -- $re $str match submatch]} {
        foreach {subStart subEnd} $submatch break
        puts [list $subStart $subEnd]
        set start [expr {[lindex $match 1] + 1}]
    }
}
p "a-b" {(-)}
```
- tclsh 8.4-9.1: prints `1 1`. CLI tcl8.4/8.6/9.1: base and fixed `5:20 subStart, 5:30 subEnd`; base0 none. (`s2-foreach-break-plain`, the same `break` idiom without the `while`, is clear on all three.)

**E3. A genuine unset read next to an array-element writer in the same command is silent** (the base build blamed the wrong variable; fixed just drops it). #3130 removed the false positive on `key` but the true warning on `x`, which base0 gave, is not recovered.

`min/r1-rev-never.tcl`
```tcl
proc p {} {
    set key a
    puts [list [incr cnt($key)] $x]
}
p
```
- tclsh 8.5, 8.6, 9.0, 9.1: `can't read "x": no such variable` (tclsh 8.4: `can't read "cnt(a)"`, its `incr` of a missing element fails first).
- CLI tcl8.6/tcl9.1: **base0** `3:33 x` (correct); **base** `3:26 key` (false positive on a variable that is set, and the real `x` is missing); **fixed** none. LSP tcl8.6/9.1 (0-based): base `2:25 key`, fixed none.
- `r2` (`lassign {1 2} x other` afterwards) and `r3` (`set x 1` afterwards) behave the same; `r4-rev-nonarray` (`[incr n]` instead of `[incr cnt($key)]`) still warns `x 2:25` on all three. fx3 `X0472`. Net effect of #3130: false positive removed, true positive not restored.

### Older (unchanged from base0 as well)

**O1. `switch` subject is never checked for an unset read** (`e3`, `e6`, and the `switch` host rows of fx3: `W0266 W0278 W0290 W0302 W0314`).

`min/e3-switch-plain.tcl`
```tcl
proc p {} {
    switch -- $k {default {}}
}
p
```
tclsh 8.4-9.1: `can't read "k": no such variable`. CLI and settled LSP on all three binaries and all dialects: no W210 (LSP tcl8.6/9.1 empty for the fixed server and base server).

**O2. A read inside an `[expr {...}]` array index after `unset` is silent** (`e4-unset-then-expr-index`: `set k 1; unset k; return [set a([expr {$k+1}]) 1]`; fx3 `W0308`). tclsh fails on `k`; no W210 on any binary. The same read without `unset` (`e1`) and `unset` with a plain index (`e5`, `4:19 k`) warn on all binaries.

## Corpus differential (tcl8.6 dialect, W210 only)

Corpus: the previous validator's 957 files (`corpus-files-small.txt`, copied to `results/corpus-files-small.txt`; tcllib-2.0/modules, tcl8.6.18/library, tk8.6.18/library and the repo `samples/`; <= 30 KB, 92 larger files skipped by the previous validator and by me). Third-party files are listed by path, not copied. **Run scope (see Limitations):** fixed (`ed81f841`) on 297 files = the 137 files with any W210 on base0 or on the previous head `899dcbed` (set "S1") plus 160 seeded-random other files (`results/corpus-sample.txt`); base (`504254ba`) on the 137 S1 files; base0 and `899dcbed` results are the previous validator's per-file JSON for the same CLI and dialect (`chunk-02-2954-2658/results/corpus-base0/`, `corpus-fixed/`, which total 344 and 354 W210 on the 957 files). Script: `scripts/corpus_compare.py`; raw: `results/corpus-s1-*.json`, `results/corpus-sample-fixed.json`, full printout `results/corpus-compare.txt`.

| Comparison | Files | W210 | New | Lost |
|---|---:|---:|---:|---:|
| base0 `e8bf0787` (previous JSON) | 957 (297 re-run) | 344 | | |
| `899dcbed` (previous validation head, previous JSON) | 957 | 354 | 14 vs base0 | 4 vs base0 |
| base `504254ba` | 137 (S1) | 354 | | |
| fixed `ed81f841` on S1 | 137 | 343 | 3 vs base0, 1 vs base | 4 vs base0, 12 vs base |
| fixed on the 160-file sample | 160 | 0 | 0 | 0 (all 160 were W210-free on base0 and `899dcbed`) |

**The 14 #3092-introduced warnings: 12 gone, 2 still present.** Gone: `09_long_code.tcl:185 start` and `185 re`, `coroutine/coro_auto.tcl:351 s`, `coroutine/coroutine.tcl:417 s`, `csv/csv.tcl:529 start`, `devtools/testutilities.tcl:419 script`, `dns/ip.tcl:527 hex`, `practcl/build/class/project/library.tcl:118 header`, `practcl/build/fileutil.tcl:162 queue`, `sasl/ntlm.tcl:356 bin`, `stringprep/tools/gen_unicode_test.tcl:115 i`, `tk8.6.18/library/ttk/ttk.tcl:61 Q`. Still present on fixed and base: `textutil/split.tcl:76:13 subStart` and `77:55 subEnd` (E2). The previous validator's "4 gone" (`doctools/mpformats/_common.tcl:292 args`, `processman/processman.tcl:112 err`, `:128 pid`, `:128 thispid`, column 1) are still gone.

**New on fixed:** 3 vs base0: the two `split.tcl` warnings above (same on base; E2) and **`samples/tcl/09_long_code.tcl:186:21 g1`, the only warning new on fixed vs base (N2)**. Nothing else is new on any of the 297 files.

**Lost warnings (true or false?):** relative to base0, 4 lost and relative to base 12 lost (the same 12 as "gone" above). I read the source of 5 of the 12 (`fileutil.tcl:162` `set queue $basedir` then `while {[llength $queue]}`; `ttk.tcl:61` `set Q .` then `while {[llength $Q]}`; `testutilities.tcl:419` `file join $script[set script {}]` after `set script ...`; csv/ip/ntlm/library/gen_unicode_test/coro_* match the previous validator's minimised repros `n02*`, `n03`, all of which tclsh runs without error and which fixed now clears) and all 4 base0-lost ones (`_common.tcl:292`: `args` is the parameter of the proc body that `c_pass` defines; `processman.tcl:112,128`: `err` is bound by `catch`, `pid`/`thispid` are parameters of the proc bodies passed to `::processman::fallback`). **No true warning was lost in the corpus.** (The one true-warning loss found, N1, needs a first-iteration read next to an array-element writer and does not occur in these files.)

**Time and hangs.** No file failed, timed out or hung: every batch (chunks of 10 or 40 files, up to 4 retries) completed with exit 0/1 and valid JSON, 0 retries recorded. A debug-build process costs about 3.3 s CPU before it reads a file (`hi.tcl`, `puts hi`: 3.29 s fixed, 4.26 s base), so per-file process timing is dominated by startup; I therefore batched, and timed the 8 largest files singly with CPU time (rusage, not wall; the shared host ran at load 30-60 so wall is about 2x CPU): fixed 5.8-23.0 s CPU (`tcllib-2.0/modules/math/bignum.tcl` 22.98, `grammar_me/me_cpucore.tcl` 22.10, `rest/rest.tcl` 20.53, `pop3d/pop3d.tcl` 16.00, `smtpd/smtpd.tcl` 14.87, `markdown/markdown.tcl` 12.41, `ripemd/ripemd128.tcl` 9.04, `tk8.6.18/library/mkpsenc.tcl` 5.79), base 5.4-24.7 s. **Seven of the eight 29 KB files exceed 5 s CPU on fixed (debug build), and fixed is not slower than base** (ratio 0.92-1.17; `results/corpus-timing.json`, `scripts/time_big.py`). Not a #3130 regression, but worth knowing if the 5 s threshold is meant for a release build.

## Limitations and deviations (read before relying on the totals)

- **Host.** The shared validation host rebooted twice mid-run (about 00:28 and 01:16 UTC, killing in-flight batches) and ran at load 30-60 with other agents' CPU-heavy runs, so every long run was made resumable and verified complete (the 512-of-612 tcl8.5 result that came from a SIGTERMed chunk was discarded and re-run; `scripts/suite.py` now retries a chunk and refuses to save an incomplete dialect). All numbers above are from complete runs.
- **Dialect coverage.** `fx`: all 5 dialects. `fx2`: tcl8.4, 8.5, 8.6, 9.1 (tcl9.0 not run: 9.0 and 9.1 agreed on every fixture of every suite where both ran, and the earlier validator's 477 family was tcl8.6/9.1 only). `fx3`: all 612 on tcl8.4 and tcl8.6; tcl8.5, 9.0, 9.1 on a fixed every-third subset (204). `fx4`: tcl8.6 only. LSP: tcl8.6 and tcl9.1 on 56 fixtures (46 + 10) plus base at tcl8.6; not every fixture.
- **Corpus scope.** fixed on 297 of 957 files, base on 137 of 957, base0 and `899dcbed` reused from the previous validator's JSON (same CLI, same dialect, same per-file `--json`), because a full three-binary run was about 2.5 CPU-hours at the observed ~2.5 s CPU per file on a host that was giving my processes under 10% of a core. The 660 files outside S1 and the sample (no W210 on base0 or on `899dcbed`) were not re-run on fixed or base, so a new W210 on a file that was clean on both of them would not be seen there (the 160-file random sample found none). The 92 large files were not run.
- **Replays.** The steward's `replay-*.sh`/`/tmp/tcl02-*` helpers were not available; the product replays used the archived python drivers (`notes/2954/.../replay.py`, `notes/2960/.../replay.py`, `notes/2658/.../replay.py`) and my `replay_pairs.py`/`native_replay.py` equivalents; fixtures for the #3113 groups were rebuilt from `release-2.2.8/tcltest-baseline`, `2117`, `2286`, `3103`, `3104` notes and verified by the native outcomes (305/305 identical) and by the archived CLI/LSP rows (305/305).
- No root-causing was attempted; mechanisms above are inference from the behaviour and the PR description ("Start ordered eager reads before synthetic effects ... Recover a sparse entry fact there").
- The tcl8.4 oracle differs from 8.5+ for `incr` of an unset variable (error), so rows like `l8`/`l11`/`r1` show a different tclsh message on 8.4; the CLI column is unaffected.

## Files

- `REPORT.md` this file; `manifest.txt`, `manifest2.txt` and `fx/`, `fx2/` (copies of the previous validator's 514 and 477 fixtures, unchanged; generators in `scripts/prev/`).
- `fx3/` (612 new fixtures) and `fx3/manifest.tsv` (id, group, expected, description); `fx3s/` (the 204-fixture subset used for 8.5/9.0/9.1); `fx4/` (46 extra shapes); `lspfx/`, `lspmin/` (LSP subsets); `min/` (53 minimised repros, `min/TABLE.md` every CLI/tclsh cell for tcl8.6, tcl8.4, tcl9.1 and the three binaries).
- `scripts/`: `replay_pairs.py`, `native_replay.py` (Part 1); `suite.py`, `analyse.py` (classification, base-to-fixed change lists); `gen_new.py` (fx3 generator); `run_lsp.py`, `lsp_compare.py`; `corpus.py`, `corpus_compare.py`, `time_big.py`; `min_table.py`; `prev/` (the previous validator's generators).
- `part1/`: replay outputs (`3092/`, `3096/`, `3113-*/`, `min/` with raw CLI JSON and per-case LSP JSON; `native-*`, `*-native.json`; `fx3113/` rebuilt fixtures).
- `results/`: `<suite>-oracle.json` (tclsh), `<suite>-cli-<bin>.json`, `<suite>-scores.json`, `<suite>-changes.tsv` (every base-to-fixed, base0-to-base and base0-to-fixed change), `<suite>-summary.md`, `*-lsp-*.json`, `lsp-compare-*.json`, `corpus-*.json`, `corpus-compare.txt`, `corpus-timing.json`, `tcllib7.json`, `new-with-3130-lost-true-warnings.tsv`, run logs.
- Third-party inputs (not copied): `/home/user/tcl-lsp/tmp/tcllib-2.0/modules/...`, `/home/user/tcl-lsp/tmp/tcl8.6.18/library/...`, `/home/user/tcl-lsp/tmp/tk8.6.18/library/...`, `/home/user/rc/samples/...`; list in `results/corpus-files-small.txt`; sources read for hand checks: `textutil/split.tcl:60-85`, `practcl/build/fileutil.tcl:159-166`, `tk8.6.18/library/ttk/ttk.tcl:58-64`, `devtools/testutilities.tcl:416-421`, `doctools/mpformats/_common.tcl:285-294`, `processman/processman.tcl:100-130`, `rc/samples/tcl/09_long_code.tcl:179-195,375-390`.
