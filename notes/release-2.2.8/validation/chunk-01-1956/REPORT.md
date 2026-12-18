# Validation: #3078 "Register the Tcllib Clay and Tool class definers" (fixes #1956)

Verdict: **PARTIAL**. Headline navigation claims hold and the control claims hold at top level and in `namespace eval`. They do not hold inside proc bodies. One new false positive, a 3x CPU cost on `httpd.tcl` and several exposed older gaps need follow-up.

## Binaries, oracle, environment

| | path | `--version` / serverInfo |
|---|---|---|
| fixed | `/tmp/claude-0/s/252694261972/scratchpad/keep/fixed-3078/{tcl,tcl-lsp-server}` | `2.2.7-437+gc3039519` (`rust` c3039519) |
| base | `/tmp/claude-0/s/252694261972/scratchpad/keep/base-3078/{tcl,tcl-lsp-server}` | `2.2.7-406+g7dfa1a15` (7dfa1a1589) |

- Oracle: `~/.local/bin/tclsh8.6` and `tclsh9.0` with `TCLLIBPATH=/home/user/tcl-lsp/tmp/tcllib-2.0/modules user=root`. `tool` needs `$env(user)`. `scripts/oracle.tcl` sources each fixture and lists new classes, local methods (`info class methods -private`), superclasses and `-all` methods. 8.6 and 9.0 outputs are in `raw/oracle-8.6/` and `raw/oracle-9.0/`.
- LSP runs: one fresh `tcl-lsp-server` per fixture and binary, empty workspace root. Dialect is set with a `# tcl-dialect: tcl8.6` directive on line 1. The server default dialect is not 8.6: `oo::class` and `my` get W002 without the directive, and `.tcl-lsp.ini` or `didChangeConfiguration` did not take effect for files outside a folder. LSP positions below are 0-based. CLI and "line:col" positions are 1-based.
- **Method error found and fixed.** My first batch reused one LSP session for many documents. It gave contaminated references and semantic tokens, because closed documents stay in the workspace index. Those results are kept only in `raw/shared-session-discarded/` and are not used. An earlier replay without the directive (default dialect) is also discarded (`raw/discard/`).
- Host was shared and loaded (load average 2 to 50). CPU times are quoted. Wall times are not comparable between runs.

## Part 1: replay of the issue and chunk 01 claims

All on fixed vs base, tcl8.6 directive except Practcl (tcl9.0). Files: `fixtures/p1/`, raw: `raw/p1-*.json`, `raw/p1b-*.json`. Positions are 1-based `line:col` of the original Tcllib files; the LSP copies carry one directive line.

| claim | base | fixed | result |
|---|---|---|---|
| `httpd.tcl` records classes | 0 classes, 0 methods | 19 classes (mime, reply, server, ...), 96 methods | PASS |
| `httpd.tcl` `connect` at 773:10, 1011:67, 1014:65 | no definition, 0 references | each: 1 definition (773:10) and 3 references | PASS |
| `cat.tcl` `Post` (72, 126, 127) | 1 def, 3 refs | same | PASS (unchanged) |
| `tool.tcl` `Config_get` (1298 call, 1314 decl) | 7 anonymous `@dynclass@N` classes, 0 def, 0 refs | 1 def and 2 references each (8 classes: the same 7 `@dynclass@N` plus `object`) | PASS. The call at 1284 inside `dict_ensemble config config {get {...}}` resolves to the definition but is not in the reference list. |
| Practcl, tcl9.0 | 13 classes | 45 entries (44 unique), 32 new | PASS. The 32 new names are exactly the `clay::define` classes in the source (34 `clay::define` sites; `::practcl::object` was already a class on base). |
| Practcl `_MorphPatterns` 3747, 3874 | 0 def, 0 refs | 1 def and 2 refs each | PASS |
| document symbols, hover | none | class and method symbols; hover on class (`oo::class create ::Foo`, "Methods: m, n") and method (`**method** ::Foo::m`) | PASS (class hover text names `oo::class create`, cosmetic) |
| namespace-local `proc define` in place of `::clay::define`, top level / `namespace eval` | n/a | only `Real` is a class, no `Ghost` | PASS (`g7-*-local-proc-in-ns`) |
| user replacement of `::clay::define` / `::tool::define`, top level / `namespace eval` | n/a | no `Ghost` | PASS (`g7-*-replace-global`, `repros/r3/replaced-top.tcl`, `replaced-in-ns-eval.tcl`) |
| same two controls **inside a proc body** | no class | **`Ghost` class and its method recorded** | **FAIL** (problem A) |
| CLI and settled LSP agree | | `httpd.tcl`: CLI 51 diagnostics, LSP 50. The one CLI-only item is W120 `::tcl::chan::memchan` at 1936:20. `cat.tcl`: 0 and 0. | PASS (the known #3039 gap) |

Part 1 also showed: `httpd.tcl` diagnostics go from 14 (11 false W210 plus 3 W111) to 50 on the LSP (see the corpus section for the new ones).

## Part 2: differential fixtures

506 fixtures (`fixtures/p2/`): 382 from `scripts/gen_fixtures.py` plus 124 from `scripts/gen_fixtures2.py`. Groups: g1 name forms (58), g2 body features (82), g3 inheritance (18), g4 inherited methods (16), g5 call styles and arity (70), g6 package and dialect (20), g7 shadows and user `define` (43), g8 plain TclOO controls (50), g9 mixed (25), g10 body commands by definer, with and without the package (102), g11 extras (22). Raw: `raw/p2-lsp-{base,fixed}.jsonl`, `raw/p2-results.json`, `raw/p2-nav-score.json`, `raw/p2-summary.txt`.

### Classes and methods (oracle = tclsh `info class`)

456 clay/tool fixtures, 434 oracle classes, 487 oracle methods (excluding tool's generated `config`, `destructor` and `E_*` ensemble names):

| | base | fixed |
|---|---|---|
| classes found | 39 | **399** |
| methods found | 38 | **438** |

Plain TclOO controls (g8, 50 fixtures): 49 of 49 classes and 45 of 45 methods on both, identical.

Not found on fixed (32 fixtures, 0 found on base as well, so not regressions): `uplevel`-wrapped definers, `[namespace current]::Foo`, definers reached through `interp alias` to a proc, `set d ::clay::define; $d`, `{*}$list`, `apply`, `namespace import`, `namespace path`, `${pkg}::define`, name `:Foo`, `oo::dialect::create` definers. `interp alias {} mydef {} ::clay::define` is resolved. Classes recorded that tclsh does not create (99): no `package require` (W120 is emitted), inline `clay::define Foo method m ...` on a missing class, wrong arity, and the two phantom `Ghost` cases of problem A.

### Go-to-definition and references (oracle-confirmed methods with exactly one `method M` declaration)

| clay/tool, 430 methods, 662 call and declaration sites | base | fixed |
|---|---|---|
| definition from a site reaches the declaration | 46 | **624** |
| references at the declaration include every site | 34 | **397** |

Remaining fixed misses (33 methods) are the dynamic-definer cases above plus two older limitations in problem E. Plain TclOO controls (38 methods, 53 sites): 53 of 53 definitions and 38 of 38 reference sets on both, identical.

### Diagnostics (all 506, settled LSP, fixed minus base)

Removed on fixed: 148 W307 "non-literal command name" (`$o m` on a known class), 53 W210 (method parameters read before set), 2 W123, 1 W308. New on fixed, sorted by what the oracle says:

| new code | count | verdict |
|---|---|---|
| W120 `clay::define`/`tool::define` requires package | 57 | by design, only where the file has no `package require` (oracle: "invalid command name") |
| W120 `"option" requires package require Tk` | 5 | **false positive** (tool body command), problem B |
| W123 hint `Unknown command 'Variable'` etc. | 21 | only in the 48 package-less fixtures, hint severity (problem D) |
| W210 | 10 | 6 true (oracle: "can't read ..."), 2 true (`undefinedvar`), **2 false** in `catch {}` (problem C) |
| W211, E001, E002, E003, W002, W105, H301, W001 | 19, 7, 14, 1, 3, 2, 2, 1 | E001/E002/E003: oracle also errors on the same line (bare `[Foo new]`, wrong arity). W002 `private`/`property` on 8.6: oracle `invalid command name`. W211: real unused sets. W001 `dict getnull`: false positive, problem E (identical on base for plain TclOO). |

No new false W307, W308 or unknown-command E/W in any runnable fixture. Every `my X` call over all real inherited methods of clay (8) and tool (30) classes is accepted (`g4-*-inherited-all`: 0 diagnostics). A mistyped `my typo` on a clay or tool class is not flagged on either binary (oracle: runtime error). That is an older false negative, kept because the class is treated as open.

### Semantic tokens

Class-name tokens typed `class`: 44 (base) vs 418. Method-name tokens typed `method`: 46 vs 522. Definition bodies are now tokenised as code instead of `string`.

Plain TclOO controls: 4 of 50 differed on the first fresh run, but a 3-repeat check on the two reported fixtures gave identical tokens on both binaries (`scripts/semrep.py`). I treat this as timing-dependent token output, not a #3078 change. Separately, the document-symbol order of `foreach n {A B} {oo::class create $n ...}` differs (B before A) on fixed.

### CLI and LSP agreement on fixtures

CLI directory run (`raw/p2-cli-dir-*.json`) vs LSP: fixed 492 of 506 agree. The 14 differences are 11 W307 that the directory run hides (it shares class knowledge across the fixtures in the directory, a CLI artefact) and the following: W120 `clay::define` after `package require TclOO` or `oo::dialect` is CLI-only (2 fixtures, problem F), one W123 hint and one W118 on a CRLF file. Base agrees on only 362: same artefact, in the other direction.

## Corpus differential (CLI, `--dialect tcl8.6`, 9.0 for the 9.0 library)

| set | files | diagnostics base / fixed | files that differ | timeouts (180 s) |
|---|---|---|---|---|
| tcllib modules ≤ 60 KB mentioning `\bclay\|tool\b` (`raw/corpus-*`) | 64 | 841 / 906 | **35** | 0 (directory run, 900 s limit) |
| 150 random tcllib controls | 150 | 1869 / 1869 | 0 | 0 |
| tcl8.6.18 library | 24 | 659 / 659 | 0 | 1 (`clock.tcl`, both) |
| tk8.6.18 library | 115 | 1300 / 1300 | 0 | 0 |
| tcl9.0.5 library | 30 | 481 / 481 | 0 | 1 (`http.tcl`, both) |
| tk9.0.5 library | 124 | 2161 / 2161 | 0 | 0 |

The 150 controls and 293 Tcl/Tk files show no change at all, so nothing outside clay/tool moved. The two timeouts are identical on both binaries and are older.

Clay/tool corpus, 64 files: 240 W210 removed (the same method-parameter false positive). New: W120 48 (27 `clay`, 3 `tool`, 18 other packages that the module fragments do not require: the #3039 gap), W001 40 (`dict getnull`), W104 44, W302 34, W103 22, W304 20, W102 10, W307 10, W101 9, W300 9, W313 9, W211 9, W212 8, W123 6, W216 4, W303 4, W002 5, W220 2, W306 2, W110 3, E004 2, E201 1, S100 1, S102 1, W311 1, W210 1. Hand-checked:
- E201 `practcl/build/class/toolset/baseclass.tcl` 145:19 is a real missing `]` in the Tcllib source (`main.tcl` line). E004 `tool/tool.tcl` 1834:17 and `tool/build/script.tcl` 29:17 are a real `} elseif {` with no condition. These are true positives that the old walk missed.
- W210 `practcl/build/class/dynamic.tcl` 87:57 `$headers` (only `header` is set) is true.
- W002 `file home` on 8.6 (5) is correct for 8.6.
- W001 `dict getnull` (40: `tool.tcl` 15, `tool/build/metaclass.tcl` 10, `httpd.tcl` 5, ...) is false: `clay` and `oo::meta` add the subcommand. Problem E.
- The W104/W302/W103/W102/W304 and similar lint codes are real lint findings on method bodies that were not walked before; I did not check each one.

## Timing

CPU seconds (user+sys) for `tcl diag`, 3 repetitions, load average 2 to 4 (`raw/timing-cli.txt`, `raw/timing-lsp-httpd.txt`, `raw/timing-cli-practcl.txt`):

| file | base | fixed |
|---|---|---|
| `cat.tcl` | 3.6 to 3.9 | 4.0 to 5.2 |
| `httpd.tcl` (CLI) | 4.6 to 6.3 | **17.3 to 17.5** (about 3x; startup is about 3.6) |
| `tool.tcl` (CLI) | 23.4 to 25.4 | 23.5 to 28.3 |
| `practcl.tcl` (CLI, tcl9.0) | 95.5 | 135.6 (+42%) |
| 64 clay/tool corpus files, one directory run | 152.6 | 215.7 (+41%) |
| 506 fixtures, one directory run | 75.5 | 88.5 (+17%) |

LSP on `httpd.tcl`: first diagnostics 2.3 s to 13.4 s, `definition` 1.6 s to 7.3 s, `references` 0.01 s to 5.5 s, server CPU 7.4 s to 35.7 s. No timeouts at 180 s in CLI mode; the LSP `tool.tcl` replay hit my own 60 s request limit once under load 10+ and passed with a larger limit.

## Problems

Classes: **New** = right on base, wrong on fixed. **Exposed** = in the claimed area, same on both or newly visible because bodies are now analysed. **Older** = unrelated to the PR.

### A. New with #3078: replaced or shadowed definer inside a proc body still declares a class

The headline control only works at top level and in `namespace eval`. Oracle: tclsh 8.6 prints `0` for `info object isa class Ghost` after calling `mk`.

`repros/r3/replaced-then-proc.tcl`:
```tcl
# tcl-dialect: tcl8.6
package require clay
proc ::clay::define {n b} {return replaced}
proc mk {} {
    clay::define Ghost {
        method m {} {return 1}
    }
}
mk
puts [info object isa class Ghost]
```
Base: no class. Fixed: class `Ghost` (selection 4:17, 0-based) and method `m` (5:15) in document symbols. Same for `repros/r3/shadow-ns-in-proc.tcl` (a namespace-local `proc define` under `::audit::clay`, `Ghost` at 7:21) and `repros/r3/tool-replaced-then-proc.tcl`. The top-level and `namespace eval` forms (`replaced-top.tcl`, `replaced-in-ns-eval.tcl`) are correct. A user `proc define` called unqualified inside a proc (`user-define-in-proc.tcl`) is also correct. Fixtures `g7-clay-proc-override-before-use-in-proc`, `g7-tool-proc-override-before-use-in-proc`.

### B. New with #3078: tool body command `option` is resolved to Tk `option`

`repros/r2/tool-option.tcl` (runs and prints `red` on tclsh 8.6 and 9.0):
```tcl
package require tool
tool::define Foo {
    option color {default red}
    method m {} {return [my cget color]}
}
```
Fixed CLI: `3:5 warning W120 "option" requires package require Tk` (LSP 2:4). Base: no diagnostic. 5 fixtures (`g10-tool-body-option`, `g4-tool-my-cget`, `g4-tool-option-forms`, `g11-tool-bad-config`, `g11-tool-option-config-call`). The other 25 tool body commands and all 25 clay body commands are accepted when the package is required.

### C. New with #3078 (instance of an older bug): false W210 on a method parameter inside `catch`

`repros/r2/catch-clay.tcl`: `catch {clay::define Foo {method m {x} {return [my n $x]} ...}}` gives `2:1 warning W210 Variable 'x' is read before it is set` on fixed and nothing on base. `x` is the method parameter (oracle: runs). The same false positive already exists on base for plain TclOO inside `catch` (`repros/r2/catch-oo.tcl` 1:1, `catch-oo-define.tcl` 2:1), so the underlying bug is Older; #3078 extends it to clay and tool. Outside `catch` the PR removes 53 such W210.

### D. New with #3078 (by design, low): package-less files get W120 plus W123 hints on every package-supplied body command

`repros/r3/nopkg-clay-Variable.tcl`: a file that calls `clay::define` without `package require clay` gets `2:1 W120 "clay::define" requires package clay` and `3:5 hint W123 Unknown command 'Variable'` (21 such hints over the 48 package-less g10 fixtures; 6 in the corpus, in `httpd/build/reply.tcl`, `practcl/build/class/module.tcl`, `tool/build/option.tcl`). Oracle: the file fails without the package anyway.

### E. Exposed (older): gaps that analysing bodies now makes visible

1. `dict getnull` after `package require clay` (or `oo::meta`) gets `W001 Unknown subcommand 'getnull' for 'dict'`. Identical on base at top level (`repros/r1/dictgetnull-top.tcl`, 3:12; oracle prints `1`) and in plain `oo::class create` bodies (`g11-oo-dict-getnull`). On fixed it now appears in clay/tool bodies: 5 in `httpd.tcl`, 40 over the corpus.
2. References at a method declaration omit the call site when the receiver is `set o [Foo new]` inside `namespace eval` (`repros/r4/refs-nseval-plain.tcl` vs `refs-nseval-clay.tcl`; plain TclOO is the same on both binaries) and when calls are adjacent substitutions `[my bm][my clay]` (`repros/r4/refs-adjacent-subst-*.tcl`).
3. `[Foo new] m 1` with too few arguments is not arity-checked although `$o m 1 2 3` is (`g11-clay-method-call-wrong-arity`, E003 only); `my typo` on a clay or tool class is not flagged (`g4-*-inherited-typo`). Both are false negatives on both binaries.
4. `clay::define Plain {method added ...}` on a plain oo class: base W308 `Unknown method 'added'`, fixed none. Oracle: the define itself errors. Edge case with no valid program.

### F. New with #3078 (minor): CLI and LSP disagree on the new W120

After `package require TclOO` or `package require oo::dialect`, the CLI reports `3:1 W120 "clay::define" requires package clay` and the settled LSP does not (`repros/r3/w120-cli-lsp-tclOO.tcl`; `g6-tclOO-only`, `g6-clay-require-other-pkg`). The CLI is right (oracle: invalid command name). The PR text lists only O100 and the memchan W120 as differences.

### G. New with #3078 (cosmetic): internal placeholder class names in the outline

A clay or tool definer with a non-literal name inside a proc gives a class symbol named `@dynclass@74` (`repros/r3/dynclass-clay.tcl`, `dynclass-clay-nscurrent.tcl`). Plain `oo::class create $n` shows `${n}` on both binaries (`dynclass-plain.tcl`). `clay::define [namespace current]::Foo` is also not resolved to `Foo` (call sites of `Foo` then get no navigation).

### H. New with #3078: analysis cost

`httpd.tcl` CPU 5.5 s to 17.4 s (CLI), LSP first diagnostics 2.3 s to 13.4 s and `references` 0.01 s to 5.5 s (see Timing). Practcl +42%, clay/tool corpus +41%. Controls and Tcl/Tk libraries are unchanged. No timeouts caused.

## Plain TclOO controls (must be unchanged)

g8: 50 fixtures. Classes, methods, diagnostics, definition and references are identical on both binaries for all 50. Semantic tokens: see above (not reproducible). Outside g8: plain `oo::class create` inside `namespace eval` with `set o [Foo new]; $o m 1` loses a base W307 on fixed (`repros/r4/refs-nseval-plain.tcl`). That matches the PR text ("scoped object receivers in namespace bodies keep their facts") and is an improvement. The `oo::define` timing change (`destructor` deferred, `initialise`/`private` unspecified) produced no diagnostic change in `g8-oo-define-*` fixtures.

## Files

- `scripts/`: `gen_fixtures.py`, `gen_fixtures2.py`, `oracle.tcl`, `lspq.py` (one session, diagnostics, symbols, semantic tokens, definition/references/hover at every word), `lspq_fresh.py` (fresh server per file), `analyze.py`, `score_nav.py`, `cli_vs_lsp.py`, `corpus_pf.py`, `corpus_pf_diff.py`, `corpus_diff.py`, `timing*.py`, `lsp_timing.py`, `semrep.py`, `part1.sh`, `part1b.sh`.
- `fixtures/p1/`, `fixtures/p1-orig/` (untouched Tcllib copies), `fixtures/p2/<name>/f.tcl`, `fixtures/corpus/`.
- `raw/`: LSP and CLI results, oracle output, corpus results (`raw/corpus/`, `raw/corpus/diff.json`, `pf-diff.json`), timing files.
- `repros/`: `r1` to `r4`, `REPRO-LOG.txt` (oracle plus CLI base and fixed for each).
- Nothing was committed, pushed, commented or filed. No product code changed. Processes I started were stopped by PID.
