# Chunk 11 handoff

The operator requested a stop and restart in a different session on 2026-12-16. Keep [#3026](https://github.com/bitwisecook/tcl-lsp/issues/3026) open. [PR #3068](https://github.com/bitwisecook/tcl-lsp/pull/3068) is published and unmerged at `ea519f550c6506496d9deeacf0ff0f0305620790`. Both `codex/2.2.8-11-3026` and `codex/2.2.8-11-3026-review-wip` point to it. The published head incorporates `rust` at `d2c967d87e4924da2dbe7a0afcb454593d37517d`. Both local gates passed on `7cd2bc8f9` before the disjoint #3058 analyser merge under Q05.5. Exact-head automated review completed with no findings and both original P2 threads are resolved. [Published-head verification](review-alias-unset/published/) · [Local gates and review](review-alias-unset/README.md)

## CI and merge

At 21:10Z, six of eight required checks had passed. The native editor test jobs were queued. Python failed before type checking when the f5report wheel build timed out downloading the report query WASM asset. GitHub refused the targeted retry while the workflow was still running. [CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/49899348159) · [Failed job](https://github.com/bitwisecook/tcl-lsp/actions/runs/49899348159/job/153782008941) · [Required-check snapshot](handoff-required-ci.tsv)

After the current workflow completes, retry Python alone on the same head with `gh run rerun 49899348159 --job 153782008941`. Diagnose any other failed job from its own logs. Recheck `origin/rust`, all eight required checks, exact-head review and resolved threads before merging. Follow the board's sync and local gate rules if upstream advances. The PR must pass CI and review before an ordinary merge into `rust`.

After merging, create and attach a fresh worktree at the merge SHA. Source `scripts/dev/agent-build-env.sh` in that worktree, provision the manifest-pinned Tcl releases and build the CLI, LSP, TclVM and standalone example with `--locked`.

```sh
cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
python3 /path/to/audit/notes/3026/replay.py "$PWD" /path/to/tcl-bin /path/to/extra-tcl /path/to/replay.json
```

The replay runner reads both controls from the audit checkout and the lifecycle fixture from the product checkout. Use the five manifest-pinned executables named `tclsh8.4`, `tclsh8.5`, `tclsh8.6`, `tclsh9.0` and `tclsh9.1`. The three supplemental source builds are `core-8-6-16`, `core-9-0-4` and `core-9-1-b0`, each with `unix/tclsh` and its matching `library`. The expected result is 48 reference rows and 96 exact product comparisons. Run fresh `tcl_probe.py diag --require-fresh --show-suppressed` for both audit controls across the five profiles, and run fresh settled LSP diagnostics for each fixture. The existing published JSON files show the arguments and expected results.

Post the clean merged replay on #3026, update its JSON rows and regenerate `TODO.md` with `python3 render-todo.py`. Update the whiteboard's **Merged & replayed** entry and close the issue after the evidence is published.

## Remaining scope

- Remaining work, in scope order:
  - #3013 (C150/C151/C169/C190/C232): replay the 8.x relative qualified global fallback, self-upvar, undefined trace-created names, stale element aliases and final scalar alias release. Start with `notes/2311/group11/review/rel-qualified-edges.tcl`, `review/self-and-root.tcl`, `review/undefined-listing.tcl`, `review-elem/elem-hold.tcl` and `notes/2935/repros/undefined-cell-reads.tcl`. The #3026 work creates a missing base for a live element alias and releases the physical search entry after its last hold. Stale whole-array aliases and the unset callback/error cases in `notes/3026/follow-up-unset-traces.tcl` remain open. Keep S4 miss classification as the shared owner.
  - #3008 (C95–C97/C104–C108/C122/C171/C230): start with the case directories in `notes/` and the `TODO.md` row links. The receipts under `notes/C97` include file, stdin, nested source, error restoration and path overrides. The C95/default-unknown and frame provenance changes share interpreter paths with 10. Claim and check `Touching` before editing.
  - #2545 (C181/C184/C185) and C172: replay compiled-local slot order, the remaining Tcl 9 `array default` private member, exact ambiguous-prefix diagnostics and release-gated private command presence. #3026 supplies the five search/statistics members. Use C241's invocation-origin accessor for the remaining direct-qualified arity wording once available. C24's compiled `array for` release decision was replayed already by 13. Start with `notes/2545/README.md`, `notes/2545/chunk13` and the C172 witnesses in `notes/2315/group12/witness`.
  - #2952 (C217) was completed by 13 and remains closed. [Clean merged verification](https://github.com/bitwisecook/tcl-lsp/issues/2952#issuecomment-7782495092)
