# Effects of unbinding in a command word

`owner-options.md` records the shared-owner review. The worktree test-first patch uses the local #2262 commit `de1af080a` as its base. Its full base patch is in the sibling #2262 notes. Both issues remain open and still need current-base verification.

## Merged and replayed (chunk 03)

PR [#3058](https://github.com/bitwisecook/tcl-lsp/pull/3058) merged at `rust` `d2c967d8`.

- **Fix:** `ir_helpers::variable_write_effects_from_commands` makes each target of a nested `DESTROYS_VARIABLE` call both a definition and an existence read. So O102 forwards no value past `[unset x]`, and the store before it stays.
- **W210:** the undef index takes the new version as a may-definition of its prior version, so W210 still reports a read whose prior is unset (`fp_rbs_20_*`). The may-definition also applies through a word-effects marker's host, which was the Codex P2 finding.
- **Replay:** [`replay.sh`](replay.sh) on a clean debug build of `d2c967d8`, over the 18 [`fixtures/`](fixtures) (the regression's hosts, existence programs and controls), 5 releases and 5 profiles: 450/450 match on stdout, stderr (script name normalised), exit status and the result through `source`. `tcl_probe.py diag --require-fresh` (tcl8.4, tcl9.1) still reports W210 on both true-negative witnesses. See [`replay-d2c967d8.txt`](replay-d2c967d8.txt).
- **Not done:** `set x 1; puts [unset x]; puts $x` draws no W210, because the prior version is bound and the may-definition is conservative. A definite kill needs the ordered-execution owner described in `owner-options.md`.
