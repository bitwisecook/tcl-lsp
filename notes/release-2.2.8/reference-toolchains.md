# Additional reference interpreters

## Tcl 9.0.4

Issues #2177, #2189 and #2275 name Tcl 9.0.4. The audit has a separate 9.0.4 build for their exact comparisons alongside the current Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, and 9.1.0 references. Upstream tag `core-9-0-4` resolves to `b68a376288c31fda7ec6b0ff8c41d33e39be095f`. The built executable reports `9.0.4` from `info patchlevel`. [Upstream source](https://github.com/tcltk/tcl/tree/core-9-0-4)

Set `ref` to a separate writable reference-tools directory and run from a rust worktree. The historical manifest selects the archived patchlevel while the repository's current reference-toolchains manifest continues to select 9.0.5.

```bash
mkdir -p "$ref"
git show 64edf23c6^:rust/tcl-dialect/data/reference-toolchains.tsv > "$ref/reference-toolchains.tsv"
TCL_LSP_TCL_REFERENCE_MANIFEST="$ref/reference-toolchains.tsv" \
  TCL_LSP_TCL_SOURCE_PARENT="$ref" \
  bash .claude/skills/fetch-tcl-source/fetch_tcl_source.sh 9.0
(
  cd "$ref/tcl9.0.4/unix"
  CFLAGS="-O2 -fcommon -Wno-implicit-int -Wno-implicit-function-declaration" ./configure --disable-shared
  make -j1
  printf 'puts [info patchlevel]\n' | env -u TCL_LIBRARY ./tclsh
)
```

The unmodified `package.test` from this tree reproduces the #2189 C Tcl baseline. It reports 403 total, 395 passed, eight skipped, and zero failures. Seven skips are under `testpreferstable` and one is Windows-only.

```bash
cd "$ref/tcl9.0.4/tests"
env -u TCL_LIBRARY ../unix/tclsh package.test
```

## Tcl 9.1b0

#2177 also names Tcl 9.1b0. The separate build uses upstream tag `core-9-1-b0` at `15a9c731c7e7373e72b07e2a3df5f0e16bc6aba7` and reports `9.1b0` from `info patchlevel`. The quoted UTF-8 witness prints `3 2` with `LANG=C.UTF-8` and `LC_ALL=C.UTF-8`, the same result as Tcl 9.1.0. [Upstream source](https://github.com/tcltk/tcl/tree/15a9c731c7e7373e72b07e2a3df5f0e16bc6aba7)

Run the same fetch and build commands against a separate `ref` directory using `git show 3354e9bc4^:rust/tcl-dialect/data/reference-toolchains.tsv`, fetch argument `9.1`, and source directory `tcl9.1b0/unix`.

## Jim Tcl 0.76–0.84

#2658 names nine Jim Tcl releases. Build the official release tags independently using the upstream `./configure` and `make -j1 jimsh`. Verify the installed command with `./jimsh --version`. [Upstream Jim Tcl releases](https://github.com/msteveb/jimtcl/tags)

| Tag | Commit |
| --- | --- |
| 0.76 | `51f65c6d38fbf86e1f0b036ad336761fd2ab7fa0` |
| 0.77 | `a9bf5975fd0f89974d689a2d9ebd0873c8d64787` |
| 0.78 | `3951ccfaa69a310cd5c8cd290090594366fd104c` |
| 0.79 | `0aa0fb4e3a38d38a49de9eb585d93d63a370dcf6` |
| 0.80 | `fb923fab4f0cf276c336d98692d00df6a943791d` |
| 0.81 | `a77ef1a6218fad4c928ddbdc03c1aedc41007e70` |
| 0.82 | `1933e5457b9512d39ebbe11ed32578aada149f49` |
| 0.83 | `f160866171457474f7c4d6ccda70f9b77524407e` |
| 0.84 | `d5243a25c488dfe751ef218828f13516e04ea2ba` |

The four #2658 snippets match their reported stdout and exit status in all 14 named shells and pinned Tcl 9.0.5. In the `unset_same_frame_alias` control, every run stops with a missing-variable error. [Original snippets and expected results](https://github.com/bitwisecook/tcl-lsp/issues/2658)
