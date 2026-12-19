# Validation of PR #3201 (fix for #3199)

Verdict: PASS for the PR's own scope (the 9 named non-stock names; 0 regressions; #3110 intact).
Pre-existing, unchanged, conservative gap noted (not caused by this PR): see "Pre-existing" below.

## Setup
- BASE = scratchpad/keep/merged-3107/tcl, MERGED = scratchpad/keep/merged-3201/tcl (debug binaries, not rebuilt).
- Name universe: union of `tcl registry-dump --dialect X` over tcl8.4/8.5/8.6/9.0/9.1/tk/expect/bpf/f5-irules/f5-tmsh
  (3467 names) + extras (unload, timerate, regex::quote, regexp::quote, ::oo::class, oo::define, tcl::prefix, ...);
  3466 kept (names with whitespace/brackets dropped). File: v3201/names.json
- Per name N one file: `proc srcI {} {return ok}; rename srcI {N}; srcI; {N}` (unique proc name per file:
  a shared `foo` across files in one `diag` run is a workspace-wide proc and hides W123 -> invalid).
  Run in 250-file chunks: `BIN/tcl diag --dialect tclX.Y --json chunks/cNN` (10 binaries x versions, results v3201/res/).
- Analyser verdict "rename succeeds" = W123 (hint) at line 3 (call of retired src); "rename fails" = no W123 (src kept).
  Also record error-severity diags (E001/E002) on line 4.
- Oracle: tclshX.Y, fresh `interp create`, `proc foo..; rename foo N` -> ERR ("command already exists") or OK; v3201/oracle8.4..9.1.txt, script oracle.tcl.
  Totals of names where tclsh errors (dest exists): 8.4=85 8.5=219 8.6=245 9.0=284 9.1=335.
- Comparison script: v3201/an.py (+cmp.py). Raw mismatches: v3201/mismatch.json.

## 1. Issue names (all 5 dialects) - MERGED matches tclsh
tclsh: rename succeeds and N is callable (prints ok) for all of these on 8.4-9.1, except where noted.

| name | version | tclsh | BASE | MERGED |
|---|---|---|---|---|
| memory | 8.4,8.5,8.6,9.0,9.1 | rename OK | no W123, false E001 | W123, no E001 (match) |
| registry | all 5 | OK | no W123, false E002 | W123, no error (match) |
| re_quote | all 5 | OK | no W123, false E002 | match |
| regex_quote | all 5 | OK | no W123, false E002 | match |
| disabled_in_irules | all 5 | OK | no W123 (src kept) | W123 (match) |
| filename | all 5 | OK | no W123 | W123 (match) |
| http | all 5 | OK | no W123 | W123 (match) |
| unload | 8.4 | OK (no unload in 8.4.20) | no W123, false E002 | W123 (match) |
| unload | 8.5,8.6,9.0,9.1 | ERR exists | kept, E002 | kept, E002 (match) |
| timerate | 8.4,8.5 | OK | W123 | W123 (match) |
| timerate | 8.6 | OK (autoloaded, tclsh 8.6.18) | no W123, false E002 | W123 (match) |
| timerate | 9.0,9.1 | ERR exists | kept, E002 | kept, E002 (match) |
| regex::quote, regexp::quote | all 5 | OK | W123 | W123 (match; already fine on BASE) |

No mismatch for any of these on MERGED. (Improvement rows = 8 rows on 8.4, 7 on 8.5/9.0/9.1, 8 on 8.6; exactly these names.)

## 2. Wide sweep: 3466 names x 5 dialects (17330 probes) vs tclsh
- Regressions vs BASE: 0. BASE vs MERGED verdict differ ONLY for the 9 names above
  (memory, registry, re_quote, regex_quote, disabled_in_irules, filename, http, unload@8.4, timerate@8.6) = 37 (name,version) rows, all improvements.
- False positives (tclsh rename succeeds, MERGED keeps source / emits E001/E002): 0 in all 5 dialects (BASE had 37).
- Spot checks (tclsh / MERGED): set,puts,string,clock ERR/kept in all; dict,chan,zlib,lmap,apply,tailcall: OK/retired on 8.4 (absent there), ERR/kept on 8.6+;
  lpop OK/retired 8.4,8.6, ERR/kept 9.0; lseq OK/retired 8.6 (no lseq in 8.6.18), ERR/kept 9.0; case ERR/kept 8.4-8.6, OK/retired 9.0 (removed);
  button OK/retired (Tk not in tclsh); parray, bgerror, callback OK/retired (autoloaded/absent), all matching.

### Pre-existing (identical on BASE and MERGED; not caused or touched by #3201)
MERGED treats the rename as succeeding (W123, src retired) where tclsh says "command already exists":
8.4: 7, 8.5: 134, 8.6: 152, 9.0: 182, 9.1: 226 names. These are the unsafe-direction-avoiding (conservative: no false E-codes)
false negatives and consist of:
- namespaced mathfunc/mathop: ::tcl::mathfunc::* / tcl::mathfunc::* and ::tcl::mathop::* / tcl::mathop::* (incl. 9.0/9.1-only: isfinite, isinf, isnan, ge, gt, le, lt; 9.1-only: acosh, cbrt, erf, gamma, log2, ... )
- ::tcl::dict::* ensemble subcommands (8.5+; getdef/getwithdefault 9.0+)
- oo::* and ::oo::class/object/define/objdefine/copy, oo::Helpers::* (8.6+; 9.0 adds abstract, configurable, singleton, callback, classvariable, link, mymethod)
- init.tcl procs: auto_execok, auto_import, auto_load, auto_load_index, auto_qualify, tclLog, unknown (all 5 versions)
- tcl::prefix (8.6+), tcl::string::cat (8.6+), tcl::unsupported::{corotype,representation} (8.6+), ::tcl::unsupported::grapheme (9.1), ::tcl::unsupported::timerate (8.6), ::tcl::process / tcl::build-info (9.0+)
Note: the issue text says "TclOO helpers, mathops, tclLog ... are all correct"; my probe disagrees (tclLog, oo::class, ::tcl::mathop::+ -> W123 on both BASE and MERGED, tclsh8.6 ERR). Minimal repro:
  printf 'proc src {} {return ok}\nrename src tclLog\nsrc\n' > q.tcl; tcl diag --dialect tcl8.6 q.tcl   # W123 + W128, tclsh8.6: can't rename to "tclLog": command already exists
Severity: low (no false errors; only a missed "kept source" fidelity). Candidate follow-up issue; out of #3201 scope.

## 3. #3110 fix not undone
Real commands: for every name where tclsh errors and the registry declares it (set, puts, string, dict(8.6+), chan, clock, lmap, apply, append, after, ...) MERGED == BASE:
src is kept (no W123) and the destination spec survives (E002 for `set` with no args, E001 for `string`).
Repro: `printf 'proc src {} {return ok}\nrename src set\nset\n' > t.tcl; tcl diag --dialect tcl8.6 t.tcl` -> W128 + E002 on both binaries.
f5-irules dialect spot check (memory, set): MERGED == BASE (iRules bans dominate).
Note (pre-existing, mentioned in the issue): W128 "renamed or deleted earlier" is still emitted for a src whose rename was judged failing (contradictory with kept source), same on BASE.

## 4. Tests
- Cargo tests not run (disk tight / would need rebuild).
- PR adds unit tests only: rust/tcl-compiler/src/analyser/diagnostics/tests.rs (+69: rename onto stock-lacking name succeeds, W123 fires, control keeps failing),
  rust/tcl-registry/src/registry.rs (+53: declares_command_at_omits_what_a_stock_interpreter_lacks, ..._follows_the_release_a_command_arrived_in).
  No runtime/rust parity vectors or tclsh-comparison vectors were added (files list: docs, registry traits/specs, the two test files only).
  Coverage gap: tests check the 7 + unload/timerate names only; nothing guards against other non-stock registry entries (the class of bug) or the pre-existing false-negative set.

## Scope limits
Names with whitespace/brackets excluded; dialects probed: tcl8.4-9.1 only (plus an irules spot check); only the diag path (not LSP rename) was exercised;
tclsh oracle = fresh `interp create` in tclshX.Y (same stock command table; Tk absent, so Tk names behave as non-existent).
