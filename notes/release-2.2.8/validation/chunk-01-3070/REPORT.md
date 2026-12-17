# Chunk 01 validation: #3070 / PR #3081 (C250-C252), release 2.2.8

Validator: independent; no product change, no push, no GitHub comment, nothing committed.
Merged `rust` `67b9a2b7`; baseline `67b9a2b7^1` = `eb43eccf`.

## Verdict: PARTIAL

- Part 1 PASS: 50/50 recorded rows reproduce byte-for-byte on the fixed binary, CLI = settled LSP, native runs identical.
- Part 2: the headline behaviour holds. For straight-line, top-level or `namespace eval` bodies, import / export / forget / delete / rename-of-source are modelled correctly; 271 site-profile cells improve (79 fixtures), 0 W138 on tcl8.6/9.0/9.1 and no new false positive anywhere vs baseline; hover names the new qualified name after a rename (21 improved nav sites, 0 nav regressions).
- One new-in-PR regression class (P1 below, low severity: a missed W138, no wrong hover): destructive realm operations (namespace delete / forget / rename of the source or of the importer) are ignored when nested in `catch`, `if`, `foreach`, `while`, `try` or a called `proc`, while the bare import they should cancel is now honoured. Baseline got these right only by never modelling imports. Several older gaps are exposed (re-export, namespace path, imports in nested bodies, stale navigation after delete/forget, W123 leaf-name suppression).

## Binaries (never rebuilt)

| role | CLI | mtime | LSP server | mtime |
|---|---|---|---|---|
| fixed | /home/user/rc/target/debug/tcl, `tcl 2.2.7-660+g67b9a2b7` | 2026-12-17 16:35:45 | /home/user/rc/target/debug/tcl-lsp-server | 2026-12-17 16:35:44 |
| baseline | /tmp/claude-0/s/252694261972/scratchpad/target-eb43/debug/tcl, `tcl 2.2.7-635+geb43eccf` | 2026-12-17 18:08:46 | .../target-eb43/debug/tcl-lsp-server | 2026-12-17 18:08:47 |

Ground truth: tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 from ~/.local/bin. Positions: CLI 1-based; LSP hover/definition 0-based (nav.py, run_lsp.py).

## Part 1: recorded fixtures (10 fixtures x 5 profiles = 50 rows)

Fixtures imp0-imp6, del0-del2 from /home/user/audit/notes/3070/repros; script part1_replay.py; data results/part1-fixed.json.

| case | 8.4 | 8.5 | 8.6 | 9.0 | 9.1 | CLI=LSP | tclsh stdout (8.4 / 8.6 / 9.1) |
|---|---|---|---|---|---|---|---|
| imp0 | ok | ok | ok | ok | ok | 5/5 | imported 1 1 / imported 0 0 / imported 0 0 |
| imp1 | ok | ok | ok | ok | ok | 5/5 | imported imported (all) |
| imp2 | ok | ok | ok | ok | ok | 5/5 | imported (all) |
| imp3 | ok | ok | ok | ok | ok | 5/5 | 1 / 0 / 0 |
| imp4 | ok | ok | ok | ok | ok | 5/5 | 1 / 0 / 0 |
| imp5 | ok | ok | ok | ok | ok | 5/5 | 1 / 0 / 0 |
| imp6 | ok | ok | ok | ok | ok | 5/5 | 1 / 0 / 0 |
| del0 | ok | ok | ok | ok | ok | 5/5 | local 1 / local 0 / local 0 |
| del1 | ok | ok | ok | ok | ok | 5/5 | local 1 1 / local 0 1 / local 0 1 |
| del2 | ok | ok | ok | ok | ok | 5/5 | local (all) |

- 50/50 CLI = LSP; 0 differences from the recorded receipt `67b9a2b7-regression-replay.json` (cli, lsp, and 50 native runs: stdout, rc, stderr identical).
- W138 equals exactly the `;# BUILTIN` lines under 8.4/8.5 and is absent on 8.6/9.0/9.1: 100/100 (results/part1-w138-check.txt).

## Part 2: adversarial suite

209 fixtures (fx/, `fx-nav/` is the same bodies in bracket form for hover/definition; generator gen.py), 386 sites, 5 families of builtin/user resolution probes. Every site prints what tclsh resolves (`catch {format %b 5}` result and `namespace origin`); truth.py ran all 209 x 5 tclsh. Site oracles: W138 expected iff the call really reaches built-in `format` and profile is 8.4/8.5; W123 expected iff tclsh says `invalid command name` (unqualified calls only); navigation expected = definition at the tagged `proc` (or none for builtin/missing) and hover naming the origin.
Runs: CLI x 5 profiles x 2 binaries (2090 runs, each fixture in its own workspace), settled LSP + nav at tcl8.5 x 2 binaries (418 runs). Scripts: gen.py, truth.py, run_cli.py, run_lsp.py, score.py, tables.py; raw: results/*.jsonl, diag-rows.json, nav-rows.json, tables.md. Families: A import basics (30), B export/re-export (10), C source mutation and chains (~50), D forget (15), E namespace delete (28), F namespace path (12), G origin/info commands (8), H ensembles (8), I qualified rename (24), J composition/control flow (40).

### Diagnostics, W138 under tcl8.4+tcl8.5 (CLI), TP / TN / FP / FN / IND

| family | fixed | baseline |
|---|---|---|
| A import basics | 34 / 36 / 10 / 0 / 0 | 34 / 6 / 40 / 0 / 0 |
| B export, re-export | 12 / 6 / 6 / 0 / 0 | 12 / 0 / 12 / 0 / 0 |
| C mutation, chains | 48 / 90 / 8 / 2 / 0 | 48 / 38 / 60 / 2 / 0 |
| D forget | 18 / 16 / 0 / 0 / 0 | 18 / 2 / 14 / 0 / 0 |
| E namespace delete | 46 / 32 / 0 / 10 / 0 | 50 / 6 / 26 / 6 / 0 |
| F namespace path | 11 / 3 / 4 / 0 / 8 | 11 / 1 / 6 / 0 / 8 |
| G origin / info commands | 4 / 12 / 0 / 0 / 2 | 4 / 0 / 12 / 0 / 2 |
| H ensembles | 12 / 3 / 0 / 0 / 3 | 12 / 0 / 3 / 0 / 3 |
| I qualified rename | 6 / 2 / 0 / 0 / 0 | 6 / 2 / 0 / 0 / 0 |
| J composition / control flow | 40 / 42 / 22 / 2 / 2 | 42 / 12 / 52 / 0 / 2 |
| **all** | **231 / 242 / 50 / 14 / 15** | 237 / 67 / 225 / 8 / 15 |

(IND = site not executed, executed with differing results, or tclsh 8.4 lacking `namespace path`/`ensemble`.) FPs fall 225 -> 50; TNs 67 -> 242. W138 on tcl8.6/9.0/9.1: 0 sites flagged, fixed and baseline.

Settled LSP at tcl8.5 (W138): fixed 116/124/26/7/3, baseline 118/37/113/5/3. CLI = LSP at (code,line): 205/209 fixtures equal for fixed (4 differ: p01-type proc body, see P8, and W111 template noise); baseline 202/209.

### Diagnostics, W123 (unqualified call sites, all profiles, CLI)

fixed 115 / 1407 / 0 / 155 / 33; baseline identical (115 / 1407 / 0 / 155 / 33). The PR did not change W123 at all; 155 FNs come from leaf-name suppression (P7).

### Fixed vs baseline

271 site-profile cells improve (CLI+LSP), 17 regress (all P1: `e13`, `e15`, `e17`, `e18`, `e25`, `j04`; CLI x tcl8.4/8.5, LSP x tcl8.5). No diagnostic code other than W138 differs between the binaries on any fixture/profile. The only new W138 reports (e08, e12, e21 S2) are TPs.

### Navigation (LSP hover + definition at each site with ground truth, tcl8.5)

| | fixed | baseline |
|---|---|---|
| sites scored | 358 | 358 |
| definition correct | 276 | 276 |
| hover correct (right kind and qualified name) | 271 | 250 |
| both correct | 260 | 239 |
| expected user proc: both correct | 147/164 | 126/164 |
| expected builtin: both correct | 74/123 | 74/123 |
| expected none: both correct | 39/71 | 39/71 |

Improved: 21 (hover shows the new qualified name after same-ns, cross-ns, to-global, global-to-ns, chain, relative-in-eval, in-proc, in-`if`, deep, loop renames, e.g. `i-same-ns`: baseline `proc ::n::foo`, fixed `proc ::n::bar`). Regressed: 0. 98 remaining failing sites are all identical on baseline: stale navigation after delete/forget (P5), old name after rename (P6), failed import (P9), and ~10 oracle artefacts (re-defined procs, my tag map keeps the first definition line).

## Problems

Minimal repros are in fx/min/; outputs in results/min.txt, results/nav-min.txt, results/matrix.txt. All W138 checks use `tcl diag --dialect tcl8.5` (8.4 identical); `tclsh` column = 8.4/8.5 (and 8.6/9.1 where it differs).

### New in #3081

**P1. Destructive realm operations nested in a body are ignored (FN W138; regression vs baseline).** Imports now bind at top level, but `namespace delete`, `namespace forget`, `rename` of the source and `rename` of the importer are not applied inside `catch`, `if`, `foreach`, `while`, `try` or a called `proc`. Matrix (results/matrix.txt, fx/min/mx-*.tcl): of 24 op x container cells where tclsh resolves to built-in, fixed misses W138 in all 24, baseline in 0 (the 4 try cells were judged against tclsh 8.6, since 8.5 has no `try`). Smallest repro, fx/min/m04-delete-catch.tcl:
```
namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format}
catch {namespace delete ::lib}
namespace eval n {puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
```
tclsh 8.4/8.5: `S=1|bad field specifier "b"|::format`; 8.6/9.1: `S=0|101|::format` (built-in). Fixed tcl8.5: no W138 (FN); baseline: W138@4:42 (TP, by accident). Same with `if {1} {...}`, `foreach i 1 {...}`, `proc go {} {namespace delete ::lib}; go`. Settled LSP agrees with the CLI. Low severity (a missed dialect warning, never a bogus one), but a behaviour change introduced by this PR; consistent handling would apply nested destructive ops the same way as the bare ones (or drop the import binding to "unknown").

(No other new-in-PR defect found: 0 new FP, 0 nav regression, no crash or error across 2090 CLI + 418 LSP runs.)

### Exposed by the PR (in scope of "realm follows import", but not handled; identical on baseline)

**P2. Re-export then import of an imported command (transitive chains) is not followed (FP W138).** fx/min/m01-reexport.tcl, plus fixtures b05, b07, c-chain-*:
```
namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format; namespace export format}
namespace eval m {namespace import ::n::format
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
```
tclsh all versions: `S=0|U|::lib::format`. Fixed and baseline tcl8.5: W138@4:24 (FP); tcl8.6: none. The PR text mentions transitive importers for renames/deletes of the import source; the chain `lib -> n -> m` is only modelled when every hop is a direct import of a proc.

**P3. Import inside `catch` / `if` / `foreach` / `while` / `switch` / proc (FP W138).** fx/min/m02-catch-import.tcl, m05-if-import.tcl, mx-import-*.tcl:
```
namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {catch {namespace import ::lib::format}
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
```
tclsh all: `S=0|U|::lib::format`. Fixed and baseline tcl8.5: W138@3:24 (FP). `catch {namespace import ...}` is a common idiom. `try {...}` bodies are handled (not FP) but not the others. 12 fixtures (j05, j07, j08, j10-j13, j15-j17, b01 second import, mx-import-*); dynamic forms (`namespace import $pat`, `namespace eval n [list ...]`, a21/a22/a24/a25) are IND-grade and not claimed.

### Older, same on baseline (not claimed by #3070 but affect the same outputs)

**P4. `namespace path` is ignored for command resolution (FP W138).** fx/min/m03-path.tcl (8.5+; 8.4 has no `namespace path`):
```
namespace eval lib {proc format args {return U}}
namespace eval n {namespace path ::lib
puts "S=[catch {format %b 5} v]|$v|[namespace origin format]"}
```
tclsh 8.5/8.6/9.0/9.1: `S=0|U|::lib::format`; fixed and baseline tcl8.5: W138@3:24. Fixtures f01, f07, f09, f10.

**P5. Hover and go-to-definition are not realm-aware for imports (stale target after delete / forget; builtin shown as user proc).** fx/min/n07c.tcl:
```
namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {namespace import ::lib::format}
namespace delete lib
namespace eval n {puts [format %b 5]}
```
tclsh 8.6/9.1: prints `101` (built-in). LSP hover on `format` line 4, fixed and baseline: `proc ::lib::format {args} {...}`, definition line 1 (stale; W138 on the same call is correct on fixed). Same after `namespace forget`, and n08-failed-import-hover.tcl (`catch {namespace import ::lib::format}` collides with the built-in, `format` stays built-in; hover names `proc ::lib::format`). 37+ nav sites (e01, e03-e08, e12, c-delete-importer, a02, ...). Imported-command hover names the source proc correctly when the import is live (n04-import-nav.tcl).

**P6. Hover/definition at the OLD name after a qualified rename still resolves to the renamed procedure.** The fix gives the right NEW name; the retired name is only dropped in the plain same-namespace case. fx/min/n01, n02, n03 (tclsh 8.6/9.1: old name is `invalid command name`):
- n01: `rename ::n::foo ::m::foo`; `namespace eval n {catch {foo}}` and `catch {n::foo}`: hover `proc ::n::foo`, definition line 1 (fixed = baseline).
- n02: `rename n::foo n::bar`; `catch {n::foo}`: hover `proc ::n::foo`; new name `n::bar` hovers `::n::bar` (fixed; baseline `::n::foo`).
- n03: `if {1} {rename ::n::foo ::n::bar}`; `catch {::n::foo}`: hover `proc ::n::foo`.
Also stale for rename inside a called proc / foreach, and `::m::bar` after `namespace delete m` (fixed hover `::m::bar`, tclsh: missing).

**P7. W123 ignores per-namespace visibility (leaf-name suppression; FN 155 sites, all profiles).** fx/min/m06-w123-leaf.tcl:
```
namespace eval lib {proc other {} {return O}; namespace export other}
namespace eval n {puts "S=[catch {other} v]|$v"}
```
tclsh all: `invalid command name "other"`. Fixed and baseline: no W123 (any proc named `other` anywhere suppresses it). Consequence: import/forget/delete effects never reach W123 for names that exist in another namespace (a01, a04, d02, d07, e11, j24...). A bare `foo` with no proc of that name anywhere does get W123 (TP 115).

**P8. CLI and LSP disagree for a proc body that precedes the import.** fx/min/p01-proc-body-before-import.tcl:
```
namespace eval lib {proc format args {return U}; namespace export format}
namespace eval n {
    proc go {} {return [format %b 5]}
    namespace import ::lib::format
    puts [go]
}
```
tclsh all: `U`. CLI tcl8.5 fixed and baseline: W138@3:32 (FP, body analysed with the definition-time realm); settled LSP: none (correct). Same in j01, j03 (4 fixtures differ in total, W111 aside).

**P9. Ensembles, `namespace origin`, `info commands` guards: no defects found** (G, H families: 0 FP, 0 FN; 5 IND from tclsh 8.4 lacking `namespace path`/`ensemble`; ensemble subcommand calls through `-map` are not resolved to the mapped command by the analyser, unchanged from baseline).

Excluded as known: #3101 (forced import not removing displaced definition, forget + reimport, delete of the evaluated namespace, rename hover skipping a TclOO instance), #3097 (unqualified `rename` in `namespace eval`; fixture c-import-force-over-builtin-n S3 is that), #3100, #3109, #3110, #3111.

## Files

gen.py (fixtures: fx/*.tcl + manifest.json; fx-nav/ bracket form), truth_runner.tcl, truth.py, run_cli.py, run_lsp.py, core.py, score.py, tables.py, matrix.py, nav.py, min_check.py, part1_replay.py; fx/min/ (minimal repros m*, n*, p*, mx-*); results/ (truth.json, cli.jsonl, lsp-tcl8.5.jsonl, lsp-quoted-tcl8.5.jsonl [first pass, quoted-word form, hover coverage poorer], diag-rows.json, nav-rows.json, tables.md, matrix.txt, min.txt, nav-min.txt, part1-*.json/.txt, cli-vs-lsp.txt).
