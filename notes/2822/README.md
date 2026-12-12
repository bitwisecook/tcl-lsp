# #2822 computed-key read-modify-write

The [exact report](repros/incr.tcl) uses `puts [incr a($k)]` after `set a(x) 1`. Fresh binaries built on `cdf9d6e100` remove the store with O126. CLI W211 starts at 1:18 and settled LSP W211 at 0:17 on all five profiles. No suppression accounts for either result.

| Repro | Original | Baseline `tcl opt --profile full` |
| --- | --- | --- |
| `incr` | `2` | Tcl 8.4.20 exits 1 with `can't read "a(x)": no such variable`. Tcl 8.5.19 through 9.1.0 print `1`. |
| `lappend` | `1 y` | `y` on all five releases |
| `append` | `1y` | `y` on all five releases |
| `quoted` | `2` | Same as the unquoted `incr` |
| `statement` | `2` | `2` and no W211 |
| `literal` and `braced` | `y` | `y` and W211 on `a(x)` |
| `unset-key` | Error on `$k` | The same error and W210 at CLI 1:38 / LSP 0:37 |

The new `computed_key_read_modify_write_keeps_the_element_store` CLI test failed on the exact `incr` witness before the production change. The rewritten program exited 1 under Tcl 8.4.20, and the original exited 0 and printed `2`. The candidate carries unnamed read-before-write target indices out of the registry's existing argument-role projection. The substitution effect pass uses its existing computed-key classifier to retain the parent array read and leaves the write opaque.

Run from the issue worktree with the pinned Tcl shells on `PATH` and the active build target in `CARGO_TARGET_DIR`. Set `repro` to one file under `repros/` and `rewrite` to a temporary file. Repeat for each of the five `release` values `8.4`, `8.5`, `8.6`, `9.0`, `9.1`.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --code W211 --code W210 --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$bin/tcl" opt --profile full --dialect "tcl$release" "$repro" > "$rewrite"
"tclsh$release" "$repro"
"tclsh$release" "$rewrite"
TCL_LSP_REQUIRE_TCLSH=1 cargo test --locked -p tcl-cli --test value_transfers_cli_opt \
  computed_key_read_modify_write_keeps_the_element_store -- --exact
```

The comparison ran each version at the same temporary script path to keep Tcl's error-location output comparable. It captured stdout, stderr and exit status and also sourced both scripts under `catch`, recording the completion code and result as a Tcl list.

## Candidate check

Fresh CLI and settled LSP agree across all five Tcl profiles after the fix. The 12 fixtures match their originals in stdout, stderr, result and exit status on the five corresponding reference shells. The three original substitutions and the punctuation and space variants retain their stores. The literal and braced controls retain W211. A missing key variable and an actual read of an unset array still draw W210. The append that creates an array is clear. [60 comparisons](candidate-validation.tsv)

The added array-name control failed before the compiler change because the optimiser dropped the stores for `a-b` and `a b`. A separate probe found W210 on a valid `append` that creates its array. The final change projects those computed-key reads into the existing synthetic word effects, so they participate in store liveness and W210 continues to check the actual substituted words.

The same store is retained when the update supplies an `if` condition or a `return` value. Each original and rewrite agreed under all five reference shells.

## Touched crate suites

The full CLI suite passed across its unit, integration and doc targets (452 passing tests). The compiler and registry suites passed (12,198 passing tests), including the WASM link controls. Six pre-existing manually run tests remained ignored under the repository's normal test tier.

Two CLI report tests first failed with `outsideWorkspace: false`. The sandbox exposed an empty `/tmp/.git`, so the report treated `/tmp` as the project root and classified its sibling fixtures as within it. Re-running the unchanged `report` target in the same worktree without that injected marker passed all 15 tests. The remaining targets then ran serially with the same toolchain and sources.

```sh
cargo test --locked -p tcl-cli --test report
cargo test --locked -p tcl-compiler -p tcl-registry
```

## Updated base and pull request

The change is commit `7bc808344`. After merging `rust` at `14bd3e929` into the branch, both regressions passed again. Fresh CLI and LSP binaries matched the existing results on every fixture and reference release. `make rust-check` and `make prep-pr` both passed at `14e04bfe4`. [PR #2922](https://github.com/bitwisecook/tcl-lsp/pull/2922) passed all 32 applicable CI checks with a clean review on the branch commit.

## Verification on rust

PR #2922 merged at `029a79b06`. Both regression tests are on rust and pass on that commit. Clean CLI and settled LSP builds match the previous diagnostics and all 70 runtime comparisons, including the `if` and `return` controls. The exact program prints `2` in Tcl 8.4.20 through 9.1.0 with its store retained. [Merged verification matrix](merged-validation.tsv)

The first post-merge rebuild reused registry and compiler artifacts from the shared target after the C211 worktree had used it. It reproduced the pre-fix output despite the merge tree matching the reviewed branch. With the build idle, `cargo clean` cleared that target. The rerun compiled both owning crates from the merged worktree and passed the differential checks and both tests.

The GitHub issue is closed completed. [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2822#issuecomment-7652899264)

## C217 follow-up

The [runtime-selected name controls](follow-up) still lose the prior element store. Both originals print `2`. On Tcl 8.4.20 the rewrites exit 1 with a missing element error, and on Tcl 8.5.19 through 9.1.0 they print `1`. Run them with the same `tcl opt` and tclsh commands above. They need a conservative read effect for a wholly computed variable or array name.
