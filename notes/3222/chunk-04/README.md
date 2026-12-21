# Tcl 9 increment operand substitution (#3222)

The baseline `fcdd6e7e4d80b32c6e5aba38ec47f59e747242c2` changes the variable amount to literal `1` in `puts "value=[incr n $d]"`. Tcl 9.0.5 and 9.1.0 print `value=9223372036854775808` before the optimisation and `value=-9223372036854775808` after it. The originals and rewrites agree under Tcl 8.4.20, 8.5.19 and 8.6.18 in the baseline. The committed CLI regression `forwarding_an_increment_operand_preserves_native_dispatch` is red on `83a7c1272f` and shows the corresponding negative-edge mismatch. `baseline-probe.json` records the fresh baseline CLI.

The compiler's O100 interpolation code keeps the original bracket script when substitution could enable scalar immediate `incr`. Tcl 9 can wrap in that instruction where the stack form widens. Command identity comes from the registry's `CellUpdate::Increment` descriptor and module rebinding facts. The existing compiler source-word adapter determines whether the proposed name and amount can use the immediate path. The S1 `NumberRead` owner supplies the numeric value. The pinned C dispatch tests the interval `-127..=127` in `TclCompileIncrCmd`. An amount of zero cannot overflow a wide integer. A namespace-local rename retains the native compile callback, so the release guard uses the module's renamed-tail facts where the executing namespace is unproven.

Pinned [native disassembly](disassembly.txt) shows `incrScalar1` changing to `incrScalar1Imm` on Tcl 9.0.5 and `incrScalar` changing to `incrScalarImm` on Tcl 9.1.0. Both immediate forms wrap while both stack-amount forms widen. Run `disassemble.tcl` with either native pin to repeat the observation.

The independent release matrix and runner are in [chunk-03-baseline](../chunk-03-baseline/README.md). [Chunk 06's controls](../chunk06/README.md) compare both operand spellings directly against the five native pins.

## Coordination with 03

[Direct renamed call](repros/alias-statement.tcl) and [direct computed head](repros/computed-head-statement.tcl) both widen on Tcl 9.0.5 before the rewrite. Running `tcl opt --profile off --enable O102 --dialect tcl9.0` against either fixture changes output to the wrapped value on the baseline. [Nested namespace rename](repros/alias-ns-visible.tcl) isolates an O100 mismatch with `--profile off --enable O100`. The full baseline additionally applies O109 and forwards the stale `n` with O102. Q04.3/A03.13 routes direct forwarding and liveness to 03 and keeps this O100 interpolation fix with 04.

## Candidate `7e05805ebf`

A fresh `tcl` and `tcl-lsp-server` build passed all 20 CLI and settled LSP diagnostic pairs (`--require-fresh`, with `--show-suppressed` for CLI). The pinned product replay matches stdout, stderr, exit status and `source` completion and result in all 40 matching-release and generic cases. The full cross-profile matrix is 114/120. The six mismatches apply an explicit Tcl 8 rewrite on Tcl 9 to the overflow witness. The candidate also retains widening under Tcl 9.0.5 on a [relative-qualified namespace rename](repros/alias-relative.tcl). The named CLI tests cover both signed edges, literal and variable amounts, a compound and quoted amount, the `-128` boundary, ordinary interpolation and both bare and relative-qualified renamed heads.

```sh
python3 notes/3222/chunk-03-baseline/replay.py \
  --binary "$TCL_WORKTREE/target/debug/tcl" \
  --tcl-bin "$PINNED_TCL_BIN" --output "$REPLAY_DIR/replay.jsonl"
```

[Raw replay matrix and diagnostic pairs](candidate-7e05805eb/)

[PR #3226](https://github.com/bitwisecook/tcl-lsp/pull/3226) publishes `7e05805ebf` on `fcdd6e7e4`. Both local gates passed on that exact head, including all 30 prep-pr smoke tests. [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50790033088) started. [Exact code review](https://github.com/bitwisecook/tcl-lsp/pull/3226#issuecomment-7910461518) completed with no findings or threads. The [four focused increment regressions](candidate-7e05805eb/targeted-exact.log) passed on the published head. The full touched suites passed on the exact reviewed tree, with 11,387 passed, zero failed and six existing ignores across 94 targets. [Per-target totals](candidate-7e05805eb/touched-suites-summary.txt)

## Merged and replayed

The exact reviewed tree merged as `3d8c5262f64b0b881567f9fb5ac74984c02467fb`. Clean owner and independent verification passed. GitHub issue #3222 closed after the replay. [Clean merge evidence](merged-3d8c5262f/README.md) · [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/3222#issuecomment-7911151128)
