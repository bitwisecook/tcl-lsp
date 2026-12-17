# Release 2.2.8 validation, chunk 01 (#973 / PR #3056): REPORT

Independent validation of PR #3056 (merged into `rust` at `eb43eccf`): W123 and editor navigation for commands deleted or renamed away earlier in the file. No product code changed, nothing pushed, nothing commented on GitHub. Everything lives in this directory (`/home/user/audit/notes/release-2.2.8/validation/chunk-01-973/`, not committed).

## Verdict: PARTIAL

- PASS: Part 1 replay (60/60 CLI == settled LSP rows, diagnostics identical to the recorded `eb43eccf` receipt) and the headline behaviour in Part 2. Against pinned tclsh, W123 true positives rise from 90 to 155 of 258 failing call sites (LSP, both tcl8.6 and tcl9.1), CLI from 106 to 155. No call that was a TP on the baseline became a FN. CLI and settled LSP agree on every diagnostic of all 548 fixed-binary fixture runs (baseline: 516/548, the original split).
- Not clean. Two new-in-#3056 behaviours, both in exotic shapes: N1 navigation lost at a live call to a qualified import when the import is renamed later in the same file; N2 a new LSP-only false W123 (and lost navigation) at a live call after a `rename` that fails inside `catch` (the CLI already had that false W123 on the baseline). Six exposed gaps older than the PR (E1-E6) leave the PR's navigation claim only partly true: stale hover/references at a retired class call, stale hover at a retired alias call, stale navigation through `namespace path`, `rename OLD ::ns::NEW` not retiring OLD, rename inside a command substitution, and a command deleted in another document.
- Known deferred shapes (#3100, #3097, #3101) were seen and are not re-reported; see "Known issues re-observed".

## Binaries

| role | path | version | mtime (UTC) |
|---|---|---|---|
| fixed CLI | `/home/user/rc/target/debug/tcl` | `tcl 2.2.7-660+g67b9a2b7` (rust `67b9a2b7`) | 2026-12-17 16:35:45 |
| fixed server | `/home/user/rc/target/debug/tcl-lsp-server` | same build | 2026-12-17 16:35:44 |
| baseline CLI | `/tmp/claude-0/s/252694261972/scratchpad/basebin/tcl` (copy of the build of `5327196f` = `eb43eccf^1`, worktree `scratchpad/base-5327196f`) | `tcl 2.2.7-602+g5327196f` | 2026-12-17 16:40:36 |
| baseline server | `.../basebin/tcl-lsp-server` | same build | 2026-12-17 16:40:36 |
| attribution CLI/server | `.../scratchpad/target-eb43/debug/{tcl,tcl-lsp-server}` (merge of #3056 alone, worktree `scratchpad/at-eb43eccf`, separate `CARGO_TARGET_DIR`) | `tcl 2.2.7-635+geb43eccf` | 2026-12-17 18:08:46 |
| tclsh pins | `~/.local/bin/tclsh8.4 8.5 8.6 9.0 9.1` | 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | 2026-12-16 09:16-09:17 |

The baseline build needed `rust/.deps` copied from `/home/user/rc/rust/.deps` (read only copy, `/home/user/rc` untouched). The first build (shared `CARGO_TARGET_DIR` of the main checkout) printed `2.2.7-602+g5327196f`, so it is the baseline.

Positions: CLI `line1:col1` are 1-based. LSP `line0:col0` are 0-based, UTF-16 columns. Part 1 rows below are `[code, line0, col0]` (0-based, as in the recorded receipt); add 1 to each for the CLI numbers (`5:21` here is `6:22` in `tcl diag`). Part 2 compares by 1-based source line.

## Part 1: replay of chunk 01's receipt (12 fixtures x 5 profiles = 60 rows)

Script `part1_replay973.py` (the recorded `replay973.py`/`replay.py`, only paths, binaries and pins changed; `--require-fresh` dropped because the fixed binary lives in a different checkout). Raw: `results/part1-fixed-*.json`, merged `results/part1-fixed-all.json`, compared against `/home/user/audit/notes/973/repros/eb43eccf-replay.json`.

- CLI == settled LSP on 60/60 rows. W123 count: 65 over the 60 rows (13 per profile).
- Diagnostics (CLI and LSP) are byte-for-byte the rows of the `eb43eccf` receipt on all 60 rows, on tcl8.4, 8.5, 8.6, 9.0 and 9.1. Positions identical.
- Definition results: identical to the receipt on every needle (the receipt's fixture file names differ for five of the bare fixtures; locations are the same).
- Hover: 10 rows differ from the receipt. At the two live calls of the rename chains (`[::saved before]`, `[::current moved]` and the bare twins, all five profiles) hover was `NO_HOVER` at `eb43eccf` and is now `proc ::saved {value} {...}` / `proc ::current {value} {...}`. An improvement from the later realm change (#3081 hover after `rename`), not a regression. No row got worse.
- Native: the 12 tclsh transcripts x 5 pins are identical to the receipt except for two fixtures (`class-retirement`, `bare-class-gap`) whose 8.4 stderr embeds the script path.

CLI==LSP rows: 60/60
| fixture | W123 (line0:col0, 0-based) CLI=LSP on all 5 profiles | other codes | nav: needle -> definition count (hover) | vs eb43eccf receipt |
|---|---|---|---|---|
| original-report | 5:21 | none | `{ helper }`->0 (NO_HOVER) | identical diagnostics; nav identical |
| renamed-target | 7:17 | (('W302', 7, 10), ('W113', 9, 5)) | `{builtin_format %d 7}`->0 (NO_HOVER); `[builtin_format %b 5]`->1 (OK) | identical diagnostics; nav identical |
| plain-proc | 3:17 | (('W302', 3, 10),) | `{helper}`->0 (NO_HOVER) | identical diagnostics; nav identical |
| revived-target | 7:17 | (('W113', 12, 5),) | `{builtin_format %d 7}`->0 (OK); `[builtin_format %b 9]`->1 (OK) | identical diagnostics; nav identical |
| alias-retirement | 4:13 | none | `[forwarded live]`->0 (NO_HOVER); `{forwarded retired}`->0 (NO_HOVER); `[forwarded revived]`->1 (OK) | identical diagnostics; nav identical |
| class-retirement | 3:13 | VARIES | `{::Sample new}`->0 (OK) | identical diagnostics; nav identical |
| conditional-retirement |  | none | `[helper]`->1 (OK) | identical diagnostics; nav identical |
| rename-chain | 5:13, 8:13 | none | `[::saved before]`->1 (OK); `[::current moved]`->1 (OK); `{::saved gone}`->0 (NO_HOVER); `{::current retired}`->0 (NO_HOVER) | identical diagnostics; tcl8.4:[::current moved] hover NO_HOVER->OK; tcl8.4:[::saved before] hover NO_HOVER->OK; tcl8.5:[::current moved] hover NO_HOVER->OK; tcl8.5:[::saved before] hover NO_HOVER->OK; tcl8.6:[::current move |
| bare-proc-gap | 3:13 | (('W302', 3, 6),) | `{helper}`->0 (OK); `[helper]`->1 (OK) | identical diagnostics; nav identical |
| bare-alias-gap | 4:13 | (('W302', 4, 6),) | `{forwarded retired}`->0 (NO_HOVER); `[forwarded revived]`->1 (OK) | identical diagnostics; nav identical |
| bare-class-gap | 2:13 | VARIES | `{Sample new}`->0 (OK); `[Sample new]`->1 (OK) | identical diagnostics; nav identical |
| bare-rename-chain | 5:13, 7:13 | (('W302', 5, 6), ('W302', 7, 6)) | `[saved before]`->1 (OK); `[current moved]`->1 (OK); `{saved gone}`->0 (NO_HOVER); `{current retired}`->0 (NO_HOVER) | identical diagnostics; tcl8.4:[current moved] hover NO_HOVER->OK; tcl8.4:[saved before] hover NO_HOVER->OK; tcl8.5:[current moved] hover NO_HOVER->OK; tcl8.5:[saved before] hover NO_HOVER->OK; tcl8.6:[current moved] hover N |
total W123 over 60 rows: 65

(`nav` column: needle -> number of definition locations, hover status, tcl8.6; needles that read `(OK)` at a retired call are on the lenient "declaration after the call" path or are the class/alias hover gap, E1/E2.)

## Part 2: adversarial suite

- 274 fixtures (`fx/`, manifest `fx/manifest.json`, generator `gen_fixtures.py`), 575 marked call sites (`mark N name; call` on each tested line). Families: A basic matrix (6 kinds x retirement forms, recreated), A0 same without recreation, B retirement inside 21 context bodies, C 40 call forms, D name/namespace forms, E recreation forms, F rename/alias chains, G `info commands` guards, H misc/controls/TclOO, I 15 multi-document workspaces. (Slightly above the 150-250 target: A0 was added late to test navigation without a later declaration.)
- Ground truth (`truth.tcl`): each top-level command of each file is run under `catch` with `unknown` wrapped, so every `invalid command name` is attributed to the site that raised it. Scored on tclsh 8.6.18 for the tcl8.6 profile and 9.1.0 for the tcl9.1 profile. A site is FAIL (tclsh: invalid command name for that exact head), OK, or IND (never executed, or failed with another error).
- Row classes: W123 at the site and FAIL = TP; absent and FAIL = FN; present and OK = FP; absent and OK = TN; IND = IND (split by whether W123 fired). "FN by design" = the site is marked `~`: the retirement is inside an if/while/for/foreach/switch/catch/try/proc/method/after body, which the PR says must not retire.
- Both binaries, CLI and settled LSP (workspace scan awaited, settled diagnostics), profiles tcl8.6 and tcl9.1. Raw rows `results/part2-raw.jsonl`, scored `results/part2-scored.json`, tables `results/part2-tables.md`. A CLI-only sweep of all fixtures on tcl8.4/8.5/8.6/9.0/9.1 (`profile_sweep.py`) differs from tcl8.6 only on 8.4/8.5 where the command under test does not exist there (try, tailcall, oo::, apply, expansion, trace, ensembles).

### Diagnostics: TP/TN/FP/FN/IND (W123 per site)

### tcl8.6 / cli

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 106 | 298 | 6 | 152 | 22 | 13 | 7 | 6 |

### tcl8.6 / lsp

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 90 | 300 | 4 | 168 | 24 | 13 | 7 | 6 |

### tcl9.1 / cli

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 106 | 298 | 6 | 152 | 22 | 13 | 7 | 6 |

### tcl9.1 / lsp

| binary | TP | TN | FP | FN | (FN by design) | IND | IND-warned | IND-silent |
|---|---|---|---|---|---|---|---|---|
| fixed | 155 | 298 | 6 | 103 | 21 | 13 | 7 | 6 |
| base | 90 | 300 | 4 | 168 | 24 | 13 | 7 | 6 |

Per family (tcl8.6, LSP, `TP/TN/FP/FN(by design)/IND`):

### Per family (tcl8.6, LSP; fixed / base)

| family | sites | fixed TP/TN/FP/FN(bd)/IND | base TP/TN/FP/FN(bd)/IND |
|---|---|---|---|
| A-basic | 72 | 10/50/0/12(0)/0 | 0/50/0/22(0)/0 |
| A0-norecreate | 50 | 10/28/0/12(0)/0 | 6/28/0/16(0)/0 |
| B-context | 102 | 16/60/1/25(21)/0 | 12/61/0/29(24)/0 |
| C-callform | 76 | 33/36/0/7(0)/0 | 30/36/0/10(0)/0 |
| D-names | 60 | 16/25/0/18(0)/1 | 8/25/0/26(0)/1 |
| E-recreate | 68 | 22/40/0/6(0)/0 | 1/40/0/27(0)/0 |
| F-chain | 57 | 22/25/3/4(0)/3 | 10/26/2/16(0)/3 |
| G-guards | 15 | 2/5/0/0(0)/8 | 1/5/0/1(0)/8 |
| H-misc | 51 | 17/20/2/11(0)/1 | 16/20/2/12(0)/1 |
| I-multidoc | 24 | 7/9/0/8(0)/0 | 6/9/0/9(0)/0 |

Fixed-vs-baseline site changes (both profiles identical):

### Site-level change fixed vs baseline (W123, tclsh truth)

- base FN -> fixed TP (cli): 98
- base FN -> fixed TP (lsp): 130
- base TN -> fixed FP (lsp): 4

No TP became FN, no TN became FN, nothing became IND-worse. The four LSP TN -> FP rows are two fixtures x two profiles: `B_if0_alias_aliasdel` (known, #3100 shape 4; CLI already had it) and `F_rename_to_self` (N2).

Sites where tclsh fails, W123 / W128 (the older "renamed or deleted earlier in this file" code):

### Supplement: sites where tclsh fails (FAIL) - W123, W128 or either, by binary (LSP)

| profile | binary | FAIL sites | W123 | W128 | W123 or W128 | neither |
|---|---|---|---|---|---|---|
| tcl8.6 | fixed | 258 | 155 | 123 | 180 | 78 |
| tcl8.6 | base | 258 | 90 | 123 | 174 | 84 |
| tcl9.1 | fixed | 258 | 155 | 123 | 180 | 78 |
| tcl9.1 | base | 258 | 90 | 123 | 174 | 84 |

CLI vs settled LSP:

- fixed: 548/548 fixture-runs agree (CLI == settled LSP, every code/position)
- base: 516/548 fixture-runs agree (CLI == settled LSP, every code/position)
- total 1064/1096. Disagreements listed below (all are base binary: the original CLI/LSP split).

Remaining fixed-binary FPs (6): `B_if0_alias_aliasdel` (known #3100), `F_rename_to_self` and `F_rename_onto_existing` (N2), `F_rename_cmdsubst` S2 (G3), `H_unknown_handler_defined`, `H_unknown_handler_after` (older: a user-defined `unknown` proc). All but `F_rename_to_self` are identical on the baseline.

IND sites (13): `F_alias_over_alias` S2, `F_alias_to_retired_target` S2 (the alias runs but its target fails, so the error names another command), `F_self_rename_in_body` S3, `D_ns_ensemble_subcmd` S2 (unknown subcommand), `H_oo_new_object_var` S1 (`$o` head) and eight `info commands`/`namespace exists`/`info exists` guards that tclsh never enters (G family: seven of them draw W123, `G_namespace_exists` does not). A W123 inside a guard that is false at run time because the command was deleted is correct statically; the baseline behaves the same.

FN breakdown (fixed, tcl8.6, 103 sites): 40 retirement/command kinds the PR does not cover (ensemble, imported command, TclOO object, `destroy`, `namespace delete`; none newly missed), 21 by design (retirement inside control-flow/proc/after/try bodies), 11 namespace-qualified or `namespace eval`-relative heads and renames (includes the #3097 shape), 8 multi-document, 7 indirect call forms (`eval "h 1"`, `{*}[list h]`, `$cmd`, `namespace inscope`), 4 conditional contexts tclsh runs differently, 3 recreation in a branch tclsh never takes, 9 other (renames inside command substitution/called procs, `package require` between deletion and call, deletion in a nested proc).

### Navigation (LSP; definition / hover / references at each marked call)

Expectations: at a call tclsh rejects, definition is empty; hover and references must not point at the deleted declaration, except where a later declaration of the same file exists (the PR keeps that lenient lookup, so hover/references there are recorded but not judged). At a live call with a tagged declaration, definition is that declaration, hover non-empty, references include it. The live-call rows include fixtures whose tag is wrong for alias/class kinds (definition lands on the alias target or a recreated class), the same on both binaries, so judge by the regression column.

| check | profile | fixed ok/total | base ok/total | fixed->base regressions (base ok, fixed bad) | improvements (base bad, fixed ok) |
|---|---|---|---|---|---|
| def at retired call (expect none) | tcl8.6 | 188/258 | 46/258 | 0 | 142 |
| def at retired call (expect none) | tcl9.1 | 188/258 | 46/258 | 0 | 142 |
| hover at retired call, no later decl (expect none) | tcl8.6 | 135/207 | 36/207 | 0 | 99 |
| hover at retired call, no later decl (expect none) | tcl9.1 | 135/207 | 36/207 | 0 | 99 |
| hover at retired call, later decl exists (lenient; info) | tcl8.6 | 17/51 | 11/51 | 0 | 6 |
| hover at retired call, later decl exists (lenient; info) | tcl9.1 | 17/51 | 11/51 | 0 | 6 |
| refs at retired call, no later decl: no stale declaration | tcl8.6 | 136/207 | 31/207 | 0 | 105 |
| refs at retired call, no later decl: no stale declaration | tcl9.1 | 136/207 | 31/207 | 0 | 105 |
| def at live call = tagged declaration | tcl8.6 | 198/260 | 200/260 | 3 | 1 |
| def at live call = tagged declaration | tcl9.1 | 198/260 | 200/260 | 3 | 1 |
| hover at live call non-empty | tcl8.6 | 230/260 | 234/260 | 4 | 0 |
| hover at live call non-empty | tcl9.1 | 230/260 | 234/260 | 4 | 0 |
| refs at live call include the declaration | tcl8.6 | 195/260 | 202/260 | 8 | 1 |
| refs at live call include the declaration | tcl9.1 | 195/260 | 202/260 | 8 | 1 |

Where the fixed server emits W123 and tclsh fails (155 sites, tcl8.6 and tcl9.1 identical):

```
Navigation at call sites where fixed LSP emits W123 and tclsh fails (TP)
tcl8.6: TP sites 155; definition empty 154/155; hover empty (no later decl) 108/121 (+34 sites with a later decl, lenient); refs without stale declaration 114/121
   hover 13 [('A0_alias_ren', '3'), ('A0_class_abs', '2'), ('A0_class_del', '2'), ('A0_class_ren', '3'), ('B_catch_class_del', '2'), ('B_eval_class_del', '2'), ('D_ns_path', '2'), ('F_abc_absolute', '1'), ('F_abc_absolute', '2'), ('F_alias_chain', '1'), ('F_builtin_deleted', '1'), ('F_builtin_moved', '1'), ('H_oo_define_after_class_deleted_method', '1')]
   refs 7 [('A0_class_abs', '2'), ('A0_class_del', '2'), ('A0_class_ren', '3'), ('B_catch_class_del', '2'), ('B_eval_class_del', '2'), ('D_ns_path', '2'), ('H_oo_define_after_class_deleted_method', '1')]
   def 1 [('D_ns_path', '2')]
tcl9.1: TP sites 155; definition empty 154/155; hover empty (no later decl) 108/121 (+34 sites with a later decl, lenient); refs without stale declaration 114/121
   hover 13 [('A0_alias_ren', '3'), ('A0_class_abs', '2'), ('A0_class_del', '2'), ('A0_class_ren', '3'), ('B_catch_class_del', '2'), ('B_eval_class_del', '2'), ('D_ns_path', '2'), ('F_abc_absolute', '1'), ('F_abc_absolute', '2'), ('F_alias_chain', '1'), ('F_builtin_deleted', '1'), ('F_builtin_moved', '1'), ('H_oo_define_after_class_deleted_method', '1')]
   refs 7 [('A0_class_abs', '2'), ('A0_class_del', '2'), ('A0_class_ren', '3'), ('B_catch_class_del', '2'), ('B_eval_class_del', '2'), ('D_ns_path', '2'), ('H_oo_define_after_class_deleted_method', '1')]
   def 1 [('D_ns_path', '2')]
```

The stale hover/references among those are the class, alias-rename and namespace-path shapes (E1-E3), builtins (`lrange` hover is the builtin registry, not a user declaration) and the two `::a`/`::b` rows, whose hover is the IPv6-literal hover on the word `::a`, not a command.

## Problems

Minimal repros are in `fx/min/`, outputs in `results/min-report.txt` and `results/min-results.json`; attribution to #3056 vs the later head in `results/attribution.json` (`attribute.py`). Every repro gives the same tclsh result on 8.6.18 and 9.1.0 (`native.tcl`) and the same analyser result on tcl8.6 and tcl9.1.

### New in #3056 (present at `eb43eccf`, absent on the `5327196f` baseline)

N1. Navigation lost at a live call to a namespace-imported command when that import is renamed or deleted later in the same file. Minimal (`fx/min/m01_import_call_before_rename.tcl`):

```tcl
namespace eval src {proc p {} {return 1}; namespace export p}
namespace eval dst {namespace import ::src::p}
dst::p
rename dst::p {}
```

tclsh 8.6.18 and 9.1.0: all four commands succeed (`dst::p` returns 1). LSP at line0 2, col0 3 (the live `dst::p`): baseline definition = `proc p` (line1 1), 4 references, hover `proc ::src::p {} {...}`. `eb43eccf` and `67b9a2b7`: definition `[]`, references `[]`, hover none. CLI/LSP W123: none on all three. The retirement is applied to the whole link instead of from the rename offset on, so earlier calls lose it (same family as #3100 shape 1, but that shape is a cross-document alias reference; this is same-document, `namespace import`, and loses definition and hover as well). Also hits `rename ::dst::p {}` and `rename dst::p dst::q` (A0_imp_abs, A0_imp_del, A0_imp_ren); `namespace forget` and the unqualified import (`m16`) are unaffected.

N2. W123 false positive, LSP side new, after a `rename` that fails inside `catch`. Minimal (`m03_rename_to_self_in_catch.tcl`):

```tcl
proc a {} {return 1}
catch {rename a a}
a
```

tclsh 8.6.18 / 9.1.0: `rename a a` raises `can't rename to "a": command already exists`, `a` still runs (`a` returns 1). `tcl diag` baseline and fixed: `W123` at 3:1 (CLI false positive already on the baseline); settled LSP baseline: none, fixed (`eb43eccf` and later): `W123` at line0 2, col0 0. Definition at that call went from `proc a` (line1 1) to empty. Second shape (`m02`): `proc a ...; proc b ...; catch {rename a b}; a`, tclsh fails the rename (target exists) and `a` runs; W123 3:1 false on both binaries (CLI and LSP), but definition/hover/references at `a` regressed from `proc a` to empty. Cause: a `rename` inside `catch` is treated as having succeeded, and the PR now feeds that into navigation and the LSP diagnostics. Rare in real code; classed new-in-PR for the LSP row and navigation, older for the CLI row.

### Exposed (behaviour older than #3056, the PR makes it visible or leaves it inconsistent with its own claim)

E1. Stale hover and references at a retired class call . `m04_class_deleted_hover_refs.tcl`:

```tcl
oo::class create Sample {method m {} {return 1}}
Sample new
rename Sample {}
Sample new
```

tclsh: line 4 `invalid command name "Sample"`. Fixed and `eb43eccf`: W123 4:1 and W128 4:1 (baseline too); at line0 3 col0 3: definition `[]` (fixed; baseline pointed at line 1), but hover still `oo::class create ::Sample` + `**Methods**: m` and references still list lines 1-4. The proc case is clean (definition, hover and references all empty, `A0_proc_*`). Same for `rename`/absolute/`ren` class forms (A0_class_abs, A0_class_del, A0_class_ren, B_catch_class_del, B_eval_class_del) and `H_oo_define_after_class_deleted_method`.

E2. Alias renamed away still hovers. `m05_alias_renamed_hover.tcl` (`proc tgt`, `interp alias {} h {} tgt`, `h`, `rename h h_moved`, `h`): line 5 draws W123 and has empty definition/references, but hover is still `**Alias** -> tgt` (`A0_alias_ren`, `F_alias_chain` S1).

E3. Namespace-path lookup still navigates to the deleted proc. `m24_namespace_path_deleted.tcl`:

```tcl
namespace eval p {proc h {} {return 1}}
namespace eval a {namespace path ::p}
rename ::p::h {}
namespace eval a {h}
```

tclsh: `invalid command name "h"`. W123 at 4:19 (CLI and LSP, baseline too). LSP at line0 3 col0 18: definition line1 1, references lines 1 and 3, hover `proc ::p::h {} {...}`, identical on baseline.

E4. `rename OLD ::ns::NEW` (and `rename OLD ns::NEW`) does not retire `OLD` for W123 or navigation. `m06_move_into_namespace.tcl`: `namespace eval n {}`, `proc h {} {return 1}`, `rename h ::n::h`, `h`. tclsh: `invalid command name "h"`. Analyser: W128 only (4:1), no W123; definition `proc h` (line 2), 3 references, hover on. Baseline and `eb43eccf` identical. Controls: `rename h g` (m06d) and the absolute form `rename ::h ::n::h` (m06c, W123 4:1, new in #3056) are handled.

E5. `rename` inside a command substitution is not seen. `m07_rename_in_cmdsubst.tcl`: `proc a ...; set x [rename a b]; a; b`. tclsh: `a` fails, `b` runs. Analyser: no W123 at `a` (FN), W123 at `b` 4:1 (FP, definition and hover empty at `b`). Same on the baseline.

E6. Command defined in another document, deleted in this one. `m21_cross_doc/` (a.tcl `proc helper ...`, c.tcl `rename helper {}` then `helper`; tclsh runs a.tcl then c.tcl: `invalid command name "helper"`). No W123 in either binary; at c.tcl line0 1 col0 3, definition is still `a.tcl` line 1. Same on the baseline; in the spirit of #973 ("deleted earlier in the file") but outside the per-document design of the PR.

### Older, not covered by the PR (no change from the baseline; listed so nobody mistakes them for regressions)

- Retirement kinds the PR does not handle: `C destroy`, `o destroy`, `rename` of an ensemble, `namespace delete`, a call through a qualified head (`a::h`, `::a::h` inside a proc body), `eval "h 1"`, `{*}[list h]`, `$cmd`, `namespace inscope`, a `package require` between deletion and call (`m09`, W123 silent, W128 present), a user-defined `unknown` proc (`m15`, W123 false). W128 fires on some of these (`m06`, `m08`, `m09`, `m10`, `m11`, `m19`), not on `m12` (ensemble), `m13` (namespace delete), `m17`, `m18`.
- References from a call to a name that has two declarations omit the first declaration although definition returns it (`m23_refs_omit_first_decl_redefined.tcl`: `proc h` / `h` / `rename h {}` / `proc h` / `h`; references at line1 2 are lines 2-5, definition is line 1). Identical on the baseline.
- `rename nosuch {}` and a second `rename a {}` of an already deleted name draw W123 on the `rename` operand (the second one is new: `F_double_delete`, W123 at 4:15 in `catch {rename a {}}`); tclsh raises `can't delete "a": command doesn't exist`, not `invalid command name`. Correct in spirit; noted as an observation.

### Known issues re-observed (not new)

- #3100 shape 4: `interp alias {} h {} tgt; if {0} {interp alias {} h {}}; h` gives W123 on `h` on the fixed binary (`m14`, `B_if0_alias_aliasdel`); baseline LSP did not, CLI did.
- #3097: `namespace eval n {rename moved {}}` then `namespace eval n {moved}`: no W123 (`m20`, `D_ns_rename_inside_eval_rel`, `D_ns_qualified_proc_in_eval`, `D_ns_current_eval_deleted_name`).
- #3100 shape 1 (cross-document references of a call made before `rename a {}`) and shapes 2 and 3 were not re-measured. #3101 shapes were not exercised.

## Files

- `REPORT.md` (this file); scripts `core.py`, `gen_fixtures.py`, `truth.tcl`, `truthscan.py`, `part1_replay.py`, `part1_replay973.py`, `part1_report.py`, `part2_run.py`, `part2_score.py`, `profile_sweep.py`, `min_check.py`, `native.tcl`, `attribute.py`.
- `fx/` (274 fixtures + `manifest.json`), `fx/part1/` (the 14 recorded fixtures), `fx/min/` (27 minimal repros: 26 files and the `m21_cross_doc/` pair).
- `results/`: `part1-fixed-*.json`, `part1-fixed-all.json`, `part1-table.md`, `part2-raw.jsonl`, `part2-scored.json`, `part2-tables.md`, `part2-changes.json`, `part2-nav-detail.json`, `nav-on-warned-sites.txt`, `truthscan-8.6.txt`, `truthscan-9.1.txt`, `profile-sweep-fixed-cli.json`, `min-report.txt`, `min-results.json`, `attribution.json`.
- Re-run: `python3 gen_fixtures.py; python3 part2_run.py results/part2-raw.jsonl -j 4; python3 part2_score.py; python3 min_check.py; python3 attribute.py` (paths to the binaries are in `core.py`).
