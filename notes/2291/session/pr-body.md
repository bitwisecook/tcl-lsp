## Summary

Fixes #2291.

Decode a written return word with the existing release-aware bytecode escape emitter. The procedure and top-level return paths share the rule. The compiler only decodes when the lexical text agrees with the return value and has source provenance. Braced values retain their spelling. Escapes that produce brackets, dollar signs, or isolated surrogates remain data.

## Validation

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2291 | yes | Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all return A for the exact case. | yes, compiler and VM | yes, 20 executable comparisons and fresh CLI disassembly | pass, original/optimised Tcl and optimised TclVM on all five releases |

The baseline TclVM prints the literal source escape in the exact case. Both focused regressions fail before the change and pass with it. Baseline disassembly on 8.6 and 9.0 shows the raw word in both return paths. The test covers ordinary and quoted escapes, escaped braces and command delimiters, literal backslashes, mixed substitutions, branches, return options and isolated surrogates. The rebuilt disassembler pushes A in both return paths under 8.6 and 9.0. The optimiser's generated Tcl keeps literal backslashes and conditional results. Before the fix, the standalone Rust interpreter already matched pinned C Tcl on the exact and shape cases across all five releases. The shared bytecode emitter is the affected path.

The full crate suites passed with 10,510 compiler tests, 1,745 VM tests, 252 Tcl CLI tests and 39 TclVM CLI tests. Six existing manual compiler tests were ignored by their own annotations. Strict Clippy flagged redundant raw-string hashes in the new test fixture. The hashes were removed and all 111 control integration tests and strict Clippy passed on rerun. An independent five-release replay compared eight additional escape cases through TclVM and C Tcl, with matching output and status.

`make rust-check` and `make prep-pr` passed, including all 30 selected Cargo smoke tests.

## Commands

```sh
cargo build -q -p tcl-vm-cli
cargo build -q --target x86_64-unknown-linux-gnu -p tcl-cli
cargo test -q -p tcl-compiler --lib emit_return_decodes_only_aligned_source_spelling
cargo test -q -p tcl-vm --test cmd_control_e2e return_decodes_word_escapes_once -- --exact
cargo test -q -p tcl-compiler
cargo test -q -p tcl-vm
cargo test -q -p tcl-vm --test cmd_control_e2e
cargo test -q -p tcl-cli
cargo test -q -p tcl-vm-cli
cargo fmt --all
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
make NPROC=1 rust-check
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
```

The tcl-probe cherry-picks are already in rust. The runtime and bytecode cases use TclVM, the shipped CLI and C Tcl directly.

[Validation receipts](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2291/session)
