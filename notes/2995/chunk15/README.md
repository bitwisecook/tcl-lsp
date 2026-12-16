# C17 and C189 profile isolation

The chunk 15 baseline is `rust` `2ecf049ad298577b935e6de13dbcb55c83ddc4e9`. This is a follow-up to #2547 and #2302, which landed in #2830 at `fff765e348`.

## Pack cache

`cargo test --locked -p tcl-spectcl --lib` passed all 259 tests in the #2995 worktree. This included the child-process fallback that explicitly removes inherited pack-cache overrides and checks for writes to its emulated user cache and temporary directory. The thread-local redirect and templated-pack replay controls also passed. The CLI child test `a_spawned_tcl_keeps_its_pack_cache_out_of_the_user_cache` passed as well. The C17 default fallback remains fixed by the #2830 merge.

## Native VS Code export

A local VS Code 1.151.0 native test host on an isolated Xorg display ran the existing `tcl-lsp.exportConfig returns configuration object` test against an emulated caller profile. The fresh local server and CLI came from the C86 worktree at `fa850d9e4`, which leaves the export and optimiser implementation at the baseline revision.

The original test passed but overwrote the emulated caller `config.ini` and changed the optimiser profile from `full` to `readability`. A regular `tcl opt --dialect tcl8.6 profile.tcl` folded the call to `puts shadowed` before the editor test and kept `puts [f 1]` afterward.

```tcl
proc f {a} {return shadowed}
puts [f 1]
```

The strengthened native regression failed at the missing private profile on `5188d8f25`. Candidate `c8c85aaa1` on `codex/2.2.8-15-2995` passed the test. The emulator's caller config matched byte for byte, the two optimiser commands agreed in output and stderr, and caller cache, index and state directories received no files. The two CLI runs used their own cache directories during that control.

All 14 native multi-folder tests passed with empty caller cache and state paths. The combined export and CLI/editor issue-report parity run also passed both selected tests. The extension formatting and partition checks passed, and the nine watchdog tests passed.

The full SpecTcl library test repeated with eight threads and passed all 259 tests, including the two earlier full-lib race witnesses. The full suite's positive executable cache tests can still initialise the existing `executable-index-key` in the supplied XDG cache, as recorded under #2547. The default bundled fallback child left its supplied cache absent.

## Gates and current branch

`make rust-check` exited 0 on `6338cdcf2` after merging `rust` at `4878ae964`. The TypeScript and installer checks in `make prep-pr` passed. The smoke process was stopped before it started Cargo compilation because the two worktrees approached the Cloud disk limit. The current head `30bba44dd` merges `rust` at `32922c361` (#3046). No VS Code test source changed upstream. Both gates are pending on the current head.

`make rust-check` exited 0 on `30bba44dd`. The real VS Code 1.151.0 export control passed again with that exact editor source and the fresh CLI and server from C86 head `4543c8ac`. `tcl_probe.py diag --require-fresh --show-suppressed` confirmed the CLI was current. The caller config, default optimiser stdout and stderr, caches and state passed the external checks. Both branches share Rust base `32922c361`. The editor branch adds TypeScript tests and runner changes, and the C86 native change is limited to issue-report metadata. The current `make prep-pr` run uses `CARGO_PROFILE_TEST_DEBUG=0` to fit the Cloud disk.

[PR #3052](https://github.com/bitwisecook/tcl-lsp/pull/3052) is open at `30bba44dd`. The current `make prep-pr` run exited 0 with test debuginfo disabled. The exact-head CLI and server then exercised the native VS Code export test successfully. `tcl_probe.py diag --require-fresh --show-suppressed` reported a current CLI from the same checkout. The caller config, default optimiser stdout and stderr, caches and state passed the external checks. The original fixture and both optimiser outputs printed `shadowed` with empty stderr and exit 0 on all five pinned Tcl releases.

## Merged replay

#3052 merged into `rust` as `80e36c3f8cf1fddb5890fe23d616850776141999`. Both local gates and all eight required CI checks passed at its exact PR head `30bba44dd`. The independent automated review had zero findings and zero inline threads. The local `make prep-pr` run disabled test debuginfo to fit the Cloud disk.

A new detached worktree at the merge SHA built both products using `cargo build --locked -p tcl-cli -p tcl-lsp-server` with its own target directory. The CLI identified itself as `2.2.7-193+g80e36c3f`. `tcl_probe.py diag --require-fresh --show-suppressed` verified the binary.

The native VS Code 1.151.0 single-folder export witness passed. It wrote the private run's configuration, and the disposable caller's `config.ini` bytes and unqualified `tcl opt` stdout and stderr were identical before and after the test. The caller cache, index and state paths received no files. The native multi-folder suite passed 14/14 and its caller Tcl config, cache, index and state paths also received no files. Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 each printed `shadowed`, wrote no stderr and exited 0 on the original witness and both optimiser outputs.

`cargo test --locked -p tcl-spectcl --lib` passed 259/259 on the merge. It included `a_pack_loading_test_leaves_no_cache_or_scratch_behind` for C17 and `evaluated_rows_replay_templated_packs_and_respect_trust` for C139/C191. The CLI child-cache protection from #2830 also passed on the earlier merged baseline.

[GitHub verification](https://github.com/bitwisecook/tcl-lsp/issues/2995#issuecomment-7776043607)
