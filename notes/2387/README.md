# #2387 — W230 for a nested `lindex` in a quoted word

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on rust 79857da2 (+ #2382 folding change), fresh
`target/debug/tcl` mtime 2026-12-08T21:26:56Z, `tcl_probe.py diag --require-fresh --show-suppressed` (1-based).

## Reproduction

- `w2387_repro.tcl`: 4:1 W230 (interval checker), 4:5 W211; missing 3:19 W230 at the quoted `$i`.
- `w2387_const.tcl` (`set i 5` control): 3:19 and 4:1 W230 — the quoted word works with a constant.
- `w2387_lrange_loop.tcl`: nothing; expected W230 at 3:19 and 4:18.
- `w2387_lrange.tcl`, `w2387_pairs.tcl`: `lrange {a b c} 3 end`, `5 end`, `string range abc 3 end`,
  `string replace abc 3 end X` past the end are missed; only `5 1` and `1 0` forms report.
- Oracle (`oracle_pairs.tcl`, `out_pairs_*.txt`): the repro prints `<>` and `i` is 5 on 8.4.20–9.1.0; the
  past-the-end `lrange`/`string range` return empty and `string replace` returns `abc` on every release.

## Causes

1. Loop-exit index: `proven_substitution` (value_transfer.rs ~5008) reads `fu.sccp.values` (the version's own value)
   instead of the block-qualified `fu.sccp.value_at(block, key)`, which carries the enumerated loop's exit value.
2. `pair_slice_empty` (bounds_checks.rs ~1630) clamps `first` to `length-1`; Tcl only raises `first` to 0
   (`const_fold::clamp_range`, `tcl_cmd_core::list::lrange` have the right rule).
3. Range-only index in a quoted word: the interval checker matches only a whole-word `[...]` (C154/C155 are its
   false positives; follow-up).

## Change (branch `claude/group10-2387`, commit dd53ad47 on rust ad097fb3)

- Cause 1: `proven_argument`/`proven_substitution` take the word's block and read `fu.sccp.value_at(block, key)`;
  the only consumer is the diagnostic re-run (`analyser/diagnostics/proven.rs`), so no rewrite changes.
- Cause 2: `pair_slice_empty` is `first.max(0) > last.min(length - 1)` (Tcl raises a negative first to 0 and lowers
  a last past the end, nothing else); it also fixes `string range abc 3 end` / `string replace abc 3 end X` (W232).
- Cause 3 (range-only index in a quoted word, C154/C155) is not in this change.
- Tests: `diagnostics/tests.rs::a_loop_exit_index_is_read_wherever_the_word_sits`, slice rows in
  `bounds_checks.rs`; W230/W232 KCS.

## Validation (branch head ac09fd2a on rust c15ee09e)

- Red first (rust's `bounds_checks.rs` + `value_transfer.rs` on the head): `cargo test -p tcl-compiler --lib
  a_loop_exit_index_is_read_wherever_the_word_sits` exit 101 (`left: ["set r [lindex $l $i]"]`) (`red-test.log`);
  fresh CLI (`--dialect tcl8.6`) and settled LSP: repro only 4:1 W230; `w2387_lrange_loop.tcl` nothing;
  `w2387_lrange.tcl` nothing; `w2387_pairs.tcl` only 3:22 and 8:22 (`red-probes.log`).
- Green: test passes; both surfaces report 3:19 + 4:1 (repro), 3:19 + 4:18 (loop), 3:18 4:22 5:18 6:11 (lrange),
  1:22 2:22 3:22 4:24 (W232) 5:26 (W232) 8:22 (pairs); `2 end` lines clean (`green-probes.log`).
- `cargo test -p tcl-compiler` exit 0 (10529 passed, 6m30s); `cargo test -p tcl-cli` exit 0 (353 passed, 14m21s).
  A container restart lost the first run; rerun from green.
- `docs/generated/value-transfers.md` regenerated (line shift), amended; `make rust-check` exit 0 (7m24s),
  `make prep-pr` exit 0 (4m20s), clean tree.

PR [bitwisecook/tcl-lsp#2868](https://github.com/bitwisecook/tcl-lsp/pull/2868). #2438 builds on this branch.
