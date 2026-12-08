## Summary

Addresses #2733.

Reuse written command and argument spans from the existing analyser walks to complete nested substitutions. The cursor can be in ordinary Tcl at file scope, in a second bracket, or in a registry-declared same-frame iRules control body. Literal braced or quoted command heads and later argument substitutions retain the written head and first argument. The LSP uses the registry for subcommand choices and the existing UTF-16 line index for the cursor.

Control-body rows carry the original owner spans. Eligibility is checked against document command mutations and procedure definitions before the file memo publishes rows. Mutation controls, computed heads and literal data retain ordinary suggestions. The warm indexed request reads the existing file-analysis memo.

## Validation

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2733 | yes | Tcl 8.6.18 and 9.0.5 agree on the completed Tcl examples. The F5 command registry and fresh LSP responses provide the iRules completion oracle. | yes | yes for the original report and the cases in this PR | n.a. |

The first baseline completion run failed the six new positive tests, with 86 passing. A second red run confirmed grouped command heads and same-frame bodies inside an outer bracket, with 94 passing. The fresh candidate preserves the screenshot and minimal results from PR #2768. It also returns `length` in the Tcl file-scope case and `scan` with `Parse a date/time string.` and `seconds` with `Return current time in seconds.` in the new nested iRules cases.

The first full server run caught the existing pure-procedure control switching from global suggestions to the correct pair across two consecutive requests. The test now waits for the server's existing final startup folding request, after workspace scan and diagnostic rescheduling. The assertions still require two identical, correct responses. The broader transient editor effect is tracked as C98. Ordinary Tcl procedure bodies, Tcl root control bodies and array indices are also confirmed gaps. The issue stays open.

## Commands

```sh
cargo fmt --all
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
cargo test -q -p tcl-compiler
cargo test -q -p tcl-lsp-core
cargo test -q -p tcl-lsp-db
cargo test -q -p tcl-lsp-server
cargo test -q -p tcl-lsp-server --test e2e completion::
cargo build -q -p tcl-lsp-server
make NPROC=1 rust-check
make NPROC=1 prep-pr
python3 .claude/skills/tcl-probe/tcl_probe.py lsp completion screenshot-same-line.tcl 7 18 --language-id tcl-irule --require-fresh
python3 .claude/skills/tcl-probe/tcl_probe.py lsp completion screenshot-multiline.tcl 8 15 --language-id tcl-irule --require-fresh
```

The tcl-probe cherry-picks are already shared through `rust`.

- [Exact before/after LSP responses, gate logs and pending controls](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/C93)
