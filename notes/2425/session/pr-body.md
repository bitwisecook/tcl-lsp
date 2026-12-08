## Summary

Fixes #2425.

Fold the command substitutions already recorded in a source-backed word by the lexer. Verify the original word span, including the correct final delimiter, before replacing it. Keep Tcl’s escape and variable-name boundaries intact when splicing a result. The pass inspects only the adjacent lexical text for escapes, avoiding repeated scans of a growing prefix when a fold is declined.

## Validation

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2425 | yes, fresh `tcl opt --profile full` produced `x1b}]y` | Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4, 9.0.5 and 9.1.0 print `x3y` | yes, exact CLI source assertion | yes, fresh CLI produced `puts "x3y"` | pass, 72 exact stdout, stderr and exit comparisons |

The extra controls cover braces and quotes containing brackets, nested comments, whole-word substitutions, protected variable names, literal dollar signs and namespace separators, bare quotes, adjacent substitutions and backslash behaviour at EOF. The exact safe fold still applies. Existing safe and declined compiler folds pass their targeted tests.

The full compiler and CLI suites passed with 10,510 and 253 tests, respectively. Strict Clippy, `make rust-check` and `make prep-pr` passed, including all 30 smoke tests.

## Commands

```sh
cargo rustc -q -p tcl-cli --bin tcl --target x86_64-unknown-linux-gnu -- -C metadata=issue2425_baseline
cargo test -q -p tcl-cli --test value_transfers_cli opt_preserves_command_substitution_boundaries_in_interpolation -- --exact
cargo test -q -p tcl-compiler --lib o129_
cargo test -q -p tcl-compiler
cargo test -q -p tcl-cli
cargo build -q -p tcl-cli --target x86_64-unknown-linux-gnu
cargo fmt --all
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
make NPROC=1 rust-check
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
```

The Tcl Probe cherry-picks are already on `rust`. The replay uses its freshness check and the CLI’s `opt --output` path, then runs the original and rewritten files under C Tcl.

[Validation receipts](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2425/session)
