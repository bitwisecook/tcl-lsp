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

## Independent review of the archived draft (opus subagent, read-only) and correction

The review found the draft's `uses_in_barrier` read side resolved operands through structured source words while
`registry_barrier_defs` (the def side) uses the plain role query on raw argument text, so some barriers got a def
with no read. Confirmed by running (rewrite/rv-*.tcl, rv-base.jsonl vs rv-draft.jsonl):

- rv-01 `dict with "d"`, rv-03 `dict with d {*}$path`, rv-05 `dict "with" d`: base correct; the draft optimiser
  deleted `set d` and the rewrite failed `can't read "d"` on 8.5–9.1 (12 mismatches).
- rv-04 `::tcl::dict::update d k v {incr v}`: broken in base the same way as `::tcl::dict::with`; fixed by both.
- rv-02 array element with a computed key: not rewritten by either.

Correction (candidate-v2.diff): the read side now mirrors the def side exactly (same command, same plain
`arg_indices_for_role` query, same `barrier_variable_key`), recording every VarWrite operand that also carries
VarRead by name and as read-before-write. This extends the existing Call-statement rule in ssa.rs (VarRead names
that are also defs are read before write) to barriers. Analyser hook offset now counts the subcommand word only
when the subcommand itself stamped the hook. The private-state SSA and analyser unit drafts are replaced by
product tests: CLI `tcl opt` over eight spellings (red on c509f3bf8), LSP definition of a body key with
computed-name and key-path controls (red on c509f3bf8; 0 locations for the direct spelling, see
definition-without-hook-parity.txt), and the CLI/LSP W211 tests.

rewrite-fixed2.jsonl: 27 scripts x 5 releases = 135 comparisons, 1 mismatch (rmw-01 under 8.4, also in base).
rewrite-base.jsonl: 25 mismatches.

## Gates on c509f3bf8 base (commit eed7049be)

    cargo test -p tcl-compiler     # 10519 passed, 0 failed, 6 ignored
    cargo test -p tcl-cli          # 339 passed, 0 failed
    cargo test -p tcl-lsp-server   # 2472 passed, 0 failed, 6 ignored
    make rust-check                # first run: rustfmt diff in the new definition test; after cargo fmt: rc=0
    make prep-pr                   # rc=0, no generated-file changes

Corpus rerun with the corrected candidate (fixed2): diag shows 0 differences on every file both runs parsed. 49
files timed out at 60 s under CPU contention from the suites (5 in the baseline) and are being rerun alone at
120 s; the opt pass was cut off by the 30-minute background limit and is pending a quiet rerun.

## Rebase

origin/rust moved to f4335bdd2 (#2778, #2781, #2780/#2417). #2417 changes ssa.rs top-level identity
(`func.top_level` instead of the `::top` name), disjoint from barrier uses. Clean rebase to 9e8c3c789; suites
and both gates are rerunning on the rebased head.
