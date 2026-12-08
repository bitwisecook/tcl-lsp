# #2287 group 4: scoped namespace import

Reporter file: https://github.com/georgtree/tclopt/blob/main/test/native.test (fetched 2026-12-08). `moved` deletes
the top-level `namespace import ::tcltest::*` and adds it as the first line of `namespace eval ::nativeTest {`.

```bash
python3 tokprobe.py <worktree>/.claude/skills/tcl-probe/tcl_probe.py rep/<variant>/native.test
```

`tokprobe.py` uses tcl-probe's `LspSession`, requires a fresh binary (freshness measured against the worktree
the probe lives in), waits for settled diagnostics, then requests `textDocument/semanticTokens/full`.

Baseline `origin/rust` d7c1f7b7, `/home/user/tcl-lsp/target/debug/tcl-lsp-server` (fresh):

| variant | -body | -result | set function | test function |
| --- | --- | --- | --- | --- |
| original | 22 decorator | 22 decorator | 8 | 22 |
| moved | 22 string | 22 string | 2 | 22 |

Token rows with 0-based positions: original-base.json, moved-base.json.

Realm controls (realm-cases.tcl, realm-cases.log), identical on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0: `-force` replaces
a local `test`; an unforced import over a local `test` fails and imports nothing else; `::tcltest::test*` imports
`testConstraint` only; `namespace forget test` removes the import; a later `proc test` replaces it; a relative
`tcltest::test` at document level names `::tcltest::test`.
