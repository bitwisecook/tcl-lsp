# Additional Tcl 9.0.4 reference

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
