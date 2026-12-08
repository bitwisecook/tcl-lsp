## Summary

Addresses #2733.

Completion uses the written command and first argument in a direct substitution inside a declared iRules event. Both the same-line and multiline forms get the two `clock` matches for `s`. The lexer and analyser collect the source spans during the existing command and substitution walks. The terminal unfinished event uses the original body and its final substitution. The database retains those positions with the document analysis and registry generation, and the request uses the existing UTF-16 line index.

The ordinary completion path still handles literal braced data, uncertain command bindings, and custom registry overlays. Bundled EDA packs can be loaded without changing the effective iRules command surface. A successful retained lookup skips the workspace read lock and request-time parsing.

## Issue validation

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2733 | yes | Tcl 8.6.18 and 9.0.5 reject the F5-only `when` command. The editor and F5 command registry provide the completion oracle. | yes | yes | n.a. |

The baseline offers 19 global items with `scan` described as `built-in`. The fresh server offers `scan` with `Parse a date/time string.` and `seconds` with `Return current time in seconds.` at both screenshot positions, in the minimal repro and with missing delimiters. The other issue examples return `length` and `HTTP::header`. Fresh literal and runtime-eval controls retain the ordinary suggestions. A command inside a second substitution or an event control body can still fall through to global suggestions. Ordinary Tcl needs the same shared cursor context. Those cases are tracked as C93, so #2733 remains open. The settled completion tests run after pack publication. The memo test verifies the repeated request reuses both analysis and syntax without executing a tracked query. Full suites passed with 1,464 registry, 10,509 compiler, 146 database, 3,714 LSP core and 2,417 server tests.

## Commands

```sh
cargo fmt --all
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
cargo test -q -p tcl-registry
cargo test -q -p tcl-compiler
cargo test -q -p tcl-lsp-db
cargo test -q -p tcl-lsp-core
cargo test -q -p tcl-lsp-server
cargo test -q -p tcl-lsp-server --test e2e 2733
cargo test -q -p tcl-lsp-db --lib event_substitution
cargo test -q -p tcl-compiler --lib event_substitution
cargo build -q -p tcl-lsp-server
make NPROC=1 rust-check
make NPROC=1 prep-pr
python3 .claude/skills/tcl-probe/tcl_probe.py lsp completion screenshot-same-line.tcl 7 18 --language-id tcl-irule --require-fresh
python3 .claude/skills/tcl-probe/tcl_probe.py lsp completion screenshot-multiline.tcl 8 15 --language-id tcl-irule --require-fresh
```

Validation logs and exact LSP responses are in the audit tracker. The two tcl-probe cherry-picks are already shared through `rust`.

- [Validation receipts](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2733)
