The channel-write arity descriptor treated a call longer than three arguments as if its first three were always valid. Apply the existing exact mode checks before choosing the first surplus word. The shared analyser uses the same registry bounds and span logic. This is the positioned diagnostic follow-up to #2645, tracked as C75 in the issue audit.

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches | Differential |
| --- | --- | --- | --- | --- | --- |
| C75 | Yes. On `puts a b c d`, E003 pointed to `d` at column 12. | Tcl 8.6.18 and 9.0.4 reject `puts a b c`. Both accept an exact leading `-nonewline`, and Tcl 8.6.18 accepts exact legacy trailing `nonewline`. | Yes. The product test disagrees on the first surplus span in three malformed calls. | Yes. E003 points to `c` at column 10 in both dialects. All 16 declarative checks passed. | N/A. Diagnostic location change. |

- `cargo build -q -p tcl-cli` before and after the patch.
- `python3 .claude/skills/tcl-probe/tcl_probe.py diag arity.tcl --tcl-bin target/debug/tcl --dialect tcl8.6 --dialect tcl9.0 --oracle --show-suppressed --require-fresh --json` on both builds, plus `cases cases.toml --tcl-bin target/debug/tcl --require-fresh`.
- Ran the prefix and guard scripts on pinned C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, with Jim Tcl 0.81 and 0.84 controls. The exact reports and commands are in the audit receipts.
- `cargo test -q -p tcl-cli --test cli diag_anchors_puts_arity_at_the_first_invalid_argument -- --exact` failed before and passed after. The test includes valid Tcl 8 legacy syntax, valid leading mode, abbreviations, dynamic mode, expansion, and unrelated arity guards.
- `cargo test -q -p tcl-registry` passed 1,463 tests. `cargo test -q -p tcl-cli` passed 252 tests.

- `cargo fmt --all` and strict workspace Clippy passed.
- A freshly built LSP server also reports E003 with zero-based position `(1, 9)` for the bare surplus call. The marked source span starts at `c`.
- `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr` passed.

PR #2762 merged into `rust` as `6a03f4e57bbda5dd083116448b5ddb86ffe508d6` with exact tested commit `0577da5bf1e70d8b9802499e46ca73c64b407c06` as a parent. All 32 executed PR checks passed. The review on that commit reported zero findings.
