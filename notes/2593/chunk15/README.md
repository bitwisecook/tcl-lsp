# C86 external autoload index paths in issue reports

Chunk 15 started from `rust` `2ecf049ad298577b935e6de13dbcb55c83ddc4e9`. The external-autoload replay changes from #2853 are already on that branch.

## Fresh baseline

A workspace file appended an absolute sibling directory to `auto_path` and invoked `external_probe`. The sibling directory contained a `tclIndex` mapping that command to `external.tcl`. A fresh `tcl report --root <workspace>` emitted the full absolute index path in both `loadTree.edges[].tclIndex` and the Markdown load tree. The target was already relative to the index directory. A separate `tcl_probe.py diag --require-fresh --show-suppressed --json` returned a fresh binary verdict and CLI exit 0.

The report regression on `95e765848` failed at the absolute index assertion with Cargo exit 101. The fixture pins the workspace root because the managed Cloud sandbox puts a `.git` mount marker in `/tmp`. The command below builds the real `tcl` binary and exercises the report and replay entry points.

```sh
cargo test --locked -p tcl-cli --test report replay_keeps_the_identity_of_an_outside_autoload_target -- --exact
```

All five shells provisioned by `make ensure-tcl-deps` ran the external-autoload fixture. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each printed `loaded`, wrote no stderr and exited 0.

## Candidate

The candidate `fa850d9e4` on `codex/2.2.8-15-2593` fingerprints external index paths at the shared report boundary. The representation retains relative workspace paths and home-relative paths. The controls cover verbatim Tcl source, unchanged replay and a changed index-relative target with the same basename. Verification and both local gates are in progress.

## Candidate replay results

On `fa850d9e4`, all 15 CLI report tests, 19 server report unit tests and 5 stdio issue-report tests passed. A direct fresh CLI report kept the outside index and target relationship through `targetBase: "tclIndex"`, emitted the fingerprint, carried one workspace source node and replayed with exit 0 and `no differences`. The real VS Code 1.151.0 report also matched every CLI bundle field apart from `generatedAt`, on a run that also exercised the #2995 profile fix.

The branch merged current `rust` `e0ab8f2b7` as `8f805fc8a` before local gates. No issue-report path changed upstream in that range.

## Local gates and fresh pre-merge replay

Both `make rust-check` and `make prep-pr` exited 0 on `58c16475c` with `rust` merged through `4878ae964`. The latter built and ran the targeted Cargo smoke manifest, including all 14 native LSP smoke tests. The resulting fresh CLI reported the fingerprint and kept the original Tcl source, replayed unchanged with exit 0 and `no differences`, and replayed the same-basename alternate target with exit 1 and the expected target diff. The five pinned Tcl shells each printed `loaded`, wrote no stderr and exited 0 again. The diagnostic probe used `--require-fresh --show-suppressed --json`.

The branch then merged `32922c361` (#3046) as `4543c8ac` to satisfy the fresh-base PR requirement. No issue-report path changed upstream. Both pinned report WASM release files passed their new checksum verifier. The local gates are running on the new head.

[PR #3051](https://github.com/bitwisecook/tcl-lsp/pull/3051) is open. Both gates passed on exact head `4543c8ac`. The freshly linked CLI repeated the no-difference and changed-target replay controls with all five pinned Tcl shells. CI and review are pending.

## Merged replay

#3051 merged to `rust` as `44ce712873eabb21d559454fe2946abf51dadd4b`. Both local gates and all eight required CI checks passed at its exact PR head `4543c8ac`. The independent automated review had zero findings and zero inline threads.

A new detached worktree at the merge SHA built both products using `cargo build --locked -p tcl-cli -p tcl-lsp-server` with its own target directory. The CLI identified itself as `2.2.7-174+g44ce7128`. `tcl_probe.py diag --require-fresh --show-suppressed` and `tcl_probe.py lsp diagnostics --require-fresh` verified both binaries. The LSP probe observed the first diagnostic publication.

The fresh report contained the outside index fingerprint in metadata, the unmodified Tcl source, one workspace node and the `external.tcl` target relative to the index. `tcl report --replay` returned exit 0 and `no differences`. Replacing the index mapping with `alternate/external.tcl` returned exit 1 and reported the changed index-relative target. On the original fixture, Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each printed `loaded`, wrote no stderr and exited 0.

[GitHub verification](https://github.com/bitwisecook/tcl-lsp/issues/2593#issuecomment-7775300455)

The same fresh privacy replay also passed on a new build of `80e36c3f8cf1fddb5890fe23d616850776141999` after the #3052 editor test isolation merge. Both replay exit statuses and the five pinned Tcl controls matched the original merged verification.
