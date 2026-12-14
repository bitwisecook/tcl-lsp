# #2939 C shim string-rep NULs

S10 routes the C shim's stored NUL encoding and decoding through `tcl-syntax::utf`, the same byte codec as the WASM runtime. The shim adds the trailing C-string NUL after encoding the value. The new owner test failed to import the borrowed-input restoration entry point in the existing module. After the change, all five standalone UTF tests passed.

## Native Tcl oracle

[The extension](repros/storednul.c) reports the bytes and length returned by `Tcl_GetStringFromObj` for [four controls](repros/storednul.tcl). Compile it against each reference Tcl's own headers and stubs library. For each pinned release, `release` is its major.minor version, `include` is its `generic` source directory, and `stubs` is the corresponding built stubs library. Run in the `repros` directory.

```sh
cc -shared -fPIC -Wall -Wextra -Werror -I"$include" storednul.c "$stubs" \
  -o "storednul-$release.so"
"tclsh$release" storednul.tcl "$release"
```

Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all print the same bytes. Empty text has length zero and an interior NUL has the stored spelling `c080`.

```text
empty {}
ascii 616263
interior 61c08062
multiple c080c3a9c080c080
```

The shim's encoding and decoding functions also passed all four matching Rust representation controls in a standalone harness, plus a damaged-byte control preceding a stored NUL. This ran alongside all five UTF owner tests. The full C shim crate suite still needs to run.

The [bundled C extension control](repros/pkga-storednul.tcl) exercises `pkga_eq` and `pkga_calc join`, including reading the stored string as a C string and decoding the joined result. The same `pkga.c` was linked against each pinned reference interpreter's headers and stubs. The 8.4 oracle build requests its native stubs version. All five native runs agree:

```text
empty 1 0 2b
ascii 1 0 6162632b616263
interior 1 0 6100622b610062
multiple 1 0 00e900002b00e90000
```

`python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed` and settled LSP diagnostics agreed on this script for every profile on the baseline. The same controls will run against `tclvm --tcl-version "$release" --static-extensions pkga-storednul.tcl` built with `tcl-vm-cli/static-extensions` on the candidate.

A fresh build of c66259ff8 in the issue worktree agreed with the native oracle on all 20 bundled extension controls and all five CLI/settled LSP comparisons. The candidate is 1ecb1f78. The syntax and C shim suites and the fresh candidate replay are running.

The candidate passed 715 tests with none ignored, including both new regressions. Its fresh CLI, language server and static-extension VM passed all 20 bundled extension controls and five CLI/settled LSP comparisons. The CLI and LSP results matched the fresh baseline snapshots byte for byte. The pre-push gates still need to run.

After merging rust `be00f1758` into the issue branch at `80c698726`, the same 715 tests and 25 fresh comparisons passed again. This run cleared the workspace crate artifacts from the shared Cargo target before rebuilding. The repository gates are running against this integrated tree.

Both `make rust-check` and `make prep-pr` passed on `80c698726`. The candidate is open in [PR #3021](https://github.com/bitwisecook/tcl-lsp/pull/3021) and [the review for this head](https://github.com/bitwisecook/tcl-lsp/pull/3021#issuecomment-7698910466) completed without findings. Merge and a clean replay of the merge commit remain pending.

[PR #3021](https://github.com/bitwisecook/tcl-lsp/pull/3021) merged at `9e1c5040d` after 32 successful CI checks. The merged-build replay is running from a detached copy of that commit after cleaning the shared workspace crate artifacts.

The clean Rust replay at `9e1c5040d` passed 718 tests and doctests from `cargo test --locked -p tcl-syntax -p tcl-cshim`, including both new regressions. The fresh CLI, language server and static-extension VM pass the four C extension controls and CLI/settled LSP comparisons on each of Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. GitHub records #2939 as completed. [Verification comment](https://github.com/bitwisecook/tcl-lsp/issues/2939#issuecomment-7699625650)
