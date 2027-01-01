# #3090: what `rust` changed in files that it deletes

Checked 1 January 2027 by the steward. #3090 at 4f9c19927e (24 December), `rust` at 8ed02eb4e9, common base 08636d0f19.
A test merge gives 19 conflicts: 5 of content (below) and 14 files that #3090 deletes and `rust` has changed since the base.

## Content conflicts

`docs/design/contracts/project-layout.md`, `docs/generated/registry-axes.md` (generated), `rust/bigip-conf-tree-rs.rev`,
`rust/tcl-compiler/src/codegen/values.rs`, `rust/tcl-vm/src/value.rs`: see the test merge for the current list.

## Program files: the change must exist in the other repository

| File here | Commit on `rust` | What it does | In the other repository (`main`, 1 January 2027) |
| --- | --- | --- | --- |
| `rust/tcl-irule-test/tcl/expr_ops.tcl` | 396c8cd6ba (#3499) | The simulator groups `~`, unary `-` and `+` with a word comparison as BIG-IP 21.1.0.4 does | `bigip-irule-testing` `tcl/expr_ops.tcl`, 5d14faa1b9: **missing**, run: `~ 1 contains "2"` gives -1, BIG-IP and `rust` give 1; `- 1 starts_with "-"` gives 0 instead of 1. There `tcl/_expr_prefixes.tcl` is generated and lists only `!` |
| `rust/tcl-irule-test/src/live.rs` | 396c8cd6ba (#3499) | The tests for that | `bigip-irule-testing` `crates/tcl-irule-test/src/live.rs`: **missing** |
| `rust/tcl-irule-test/tcl/state_layers.tcl` | c12fc730d7 | `log_capture` reads the clock with `::clock clicks`, not `::tcl::clock::clicks` | `bigip-irule-testing` `tcl/state_layers.tcl` line 1000: **missing** |
| `rust/bigip-report-gen/rust/src/apm.rs` | 0b53429d94 | The APM report finds stanzas with the parser of `bigip-conf-tree-rs`, so a lone quotation mark in an iRule hides nothing after it | `bigip-report` `crates/bigip-report/src/apm.rs`, 7ac3e038f3: still has its own scan that pairs quotation marks (read, not run) |
| `rust/tcl-bigip/src/rule_extract.rs` | 0b53429d94 | The same for the iRules of a configuration | Not compared: depends on where #3090 takes this code from |

The same commit 0b53429d94 also changed `rust/tcl-lsp-core/src/bigip.rs` (outline and folding), which #3090 keeps, and pinned
`bigip-conf-tree-rs` at fc1ffd9183. That branch's three repairs are in its `main` as f58f1948, 5b4a683d and f096638c.
#3090 pins `bigip-shared-object-v5`, which has none of them; `bigip-shared-object-v12` has the first two.
**The pin has to be at f096638c or later**, in tcl-lsp and in every repository that it pins.

## Lock and requirement files

| File here | Commits on `rust` |
| --- | --- |
| `rust/bigip-query-wasm/Cargo.lock`, `rust/bigip-report-gen/python/Cargo.lock`, `rust/bigip-report-gen/wasm/Cargo.lock` | 36c121499a (lock files refreshed; nothing to carry over) |
| `rust/bigip-report-gen/frontend/package.json`, `package-lock.json` | edf5cb8325 (TypeScript 7.1.2; `bigip-report` has 7.0.2) |
| `rust/bigip-report-gen/python/deploy/pages-build-requirements.in`, `pyz-build-requirements.in` | 8f2b6bd1d9 |
| `rust/bigip-report-gen/python/deploy/pages-build-requirements.txt`, `pyz-build-requirements.txt` | 8f2b6bd1d9, 555f925f71 |
