# #3001 (C38, C41, C51, C52, C74)

## Baseline: `rust` `fc403abd`, before any change

`replay.sh` compares each script with its `tcl opt` rewrite under tclsh 8.4–9.1 and the profiles readability, standard, full, aggressive and default. It checks stdout, stderr, exit status and the `source` result, with `q` on stdin.

- **Inputs:** the witness sets in `notes/2262`, `2305`, `2415` and `2414`, plus `fixtures/` here.
- **C38, C41, C51:** every cell matches. The only differences are error-trace line numbers in corpus files that fail at `package require` in both versions.
- **C52:** reproduces as a missed fold. `ns::inc` (`variable n; incr n`) left the caller's local `n` overdefined, so O100 did not fold `return $n`. With a differently named namespace variable it did.
- **C74:** reproduces more widely than recorded. `inline_proc` and `extract_proc` checked command heads only, so `info level` in any bracket moved frames, and a joined multiword `expr` hid brackets.

## Fix: PR #3149, merged at `rust` `20e45ead`

- **C74:** the shared `refactor::reaches_frame` (`FRAME_REACH_TRAITS` through the resolved subcommand) and `refactor::joins_substituting_expression` (`EXPR_CONCATENATES_ARGS`).
- **C52:** `cfg_builder::global_write_info::linked_locals`. A callee's plain outer write defines a procedure caller's local only when the caller's body may link it.

## Merged replay: clean release build of `20e45ead`

[`replay-20e45ead.log`](replay-20e45ead.log) and [`replay-summary-20e45ead.txt`](replay-summary-20e45ead.txt):

- **Witness cells:** 1,400. 1,315 match byte for byte. The other 85 are in `graphops-stmt`, `lmap`, `nettool-stmt` and `tqueue-stmt`, which fail at `package require` (or at `lmap` on 8.4) in both versions and differ only in the error trace's script name and line number. With those normalised, all 100 cells of the four files match.
- **C52 witness:** folds to `return 1` and prints `1` on 8.4–9.1, as tclsh does.
- **Regressions:** `opt_folds_a_local_that_a_namespace_callee_cannot_reach`, the two refactor regressions and `late_alias_call_inside_proc_uses_projected_global_write_summary` all pass.
- [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3001#issuecomment-7829256592).
