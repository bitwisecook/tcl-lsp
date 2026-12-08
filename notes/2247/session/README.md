# #2247 session receipts (2026-12-08, branch claude/dict-with-2247 from rust c509f3bf8)

Interpreters: ~/.local/bin/tclsh{8.4,8.5,8.6,9.0,9.1} = 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (make ensure-tcl-deps).

## Reproduction on fresh unfixed binaries (c509f3bf8)

    python3 .claude/skills/tcl-probe/tcl_probe.py diag original-*.tcl proc-*.tcl --dialect tcl8.6 --require-fresh --show-suppressed --oracle
    python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics FILE --require-fresh --settle

before-diag.txt / before-lsp.txt: direct spelling draws W211 on `d` (CLI 1:5 and 2:9, 1-based) plus the
intended W143; the `dict with` control draws neither. W002 is already gone. oracle-before.tsv: 8.5–9.1 run both
spellings identically (exit 0, same stdout, empty stderr); 8.4 has no dict.

## Test-first

Archived product-test-first, ssa-by-name-test and dict-with-scope-test-first patches applied cleanly to c509f3bf8.
red-cli.log, red-lsp.log, red-compiler.log: all four regressions fail (W211 lines [2, 6] vs [6]; LSP {1,5} vs {5};
SSA class Substituted vs Name; analyser binds neither key for the qualified spelling). The dynamic-dictionary
control passes before the fix.

## Rewrite comparison (rewrite_compare.py, scripts in rewrite/)

    python3 rewrite_compare.py BIN rewrite rewrite-{base,fixed}.jsonl

21 scripts x 5 releases = 105 comparisons of original vs `tcl opt --dialect tcl8.6`, stdout + stderr + exit.
base: 21 mismatches. 20 are `::tcl::dict::with` scripts on 8.5–9.1: the optimiser deletes the dictionary's `set` as
a dead store and the rewritten script fails `can't read "d"`. That is the user-visible wrong rewrite behind the W211.
fixed: 1 mismatch, also present in base: rmw-01 under 8.4 (no `dict`), where the tcl8.6-dialect rewrite drops
lines and the error trace line moves. Outside the requested dialect.

## Corpus blast radius (corpus_diag.sh / corpus_opt.sh / cmp.py)

1588 files: tcl8.6.18 tests+library, tcl9.0.4 tests, tcllib-2.0 modules; `--dialect tcl8.6`.
diag: 79020 diagnostics before and after, 0 differences (5 files time out at 60 s in both).
opt: 0 differing outputs, identical exit codes (3 timeouts in both).
