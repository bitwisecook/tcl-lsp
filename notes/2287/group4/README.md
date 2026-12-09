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

## Red first through the LSP (2026-12-08)

The test-first e2e from claude/group4-2287 applied to the baseline checkout (/home/user/tcl-lsp at d7c1f7b7) and reverted after:

    cargo test -p tcl-lsp-server --test e2e semantic_tokens

97 passed, 1 failed, 1 ignored: tcltest_import_colours_only_subsequent_calls_in_the_destination_namespace,
`line 6: -body  left: Some("string") right: Some("decorator")` (red-e2e.log).

## Fix status (2026-12-08, claude/group4-2287, base d7c1f7b7)

The realm pass applies `namespace import` / `namespace forget` facts in source order inside the namespace they are
written in (ImportScan: lazily built export index on the first glob, collision abort without `-force`, a later
definition replaces an import, `FactBinding::Vacated` for a forget). The global import pre-pass is removed.

Unit test rewritten after the first compiler run: it asserted `::tcltest::test*` imports `testConstraint`, which is
true in Tcl but the registry marks only `tcltest::test` as exported (new finding C148, kept out of this fix). New
controls (realm-unit.tcl, realm-unit.log) agree on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0:
f:::tcltest::test, u import fails and test stays ::u::test, g `te?t` imports ::tcltest::test, q forget leaves no
`test`, p:::p::test, top:::tcltest::test.

Suites (wt-2287): tcl-registry 1469 passed; tcl-compiler 10523 passed 6 ignored; tcl-lsp-server 2471 passed 6
ignored (the reporter e2e passes). Note: two earlier runs continued into their server step concurrently and shared
the log; the authoritative run is the last one (exit 0) after all others ended.

Fresh token probe (wt-2287 probe copy, binary mtime 2026-12-08T21:56:21Z, stale false):

| variant | -body | -result | set function | test function |
| --- | --- | --- | --- | --- |
| original | 22 decorator | 22 decorator | 8 | 22 |
| moved | 22 decorator | 22 decorator | 8 | 22 |

(fixed-original.json, fixed-moved.json; baseline moved was 22 string / 22 string / 2 / 22.)

Gates: make rust-check failed first on clippy::type_complexity (boxed matcher in ImportScan::forget; rewritten as a
plain closure over (written, scoped), realm unit tests 27 passed) and then on the registry-axes ratchet (`realm.rs`
0 unwaived sites against a pin of 1: the removed pre-pass was its only site); pin removed and
docs/generated/registry-axes.md regenerated. make rust-check exit 0, make prep-pr exit 0. KCS
command-option-highlighting page describes scoped imports.

Commit bf170a56 on claude/group4-2287, PR https://github.com/bitwisecook/tcl-lsp/pull/2828.
