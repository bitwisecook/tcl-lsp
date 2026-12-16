# C161 cross-version variable oracle locale

The `e0ab8f2b7` baseline passed 44/44 under `C.UTF-8` and failed 5 of 44 under `C`. The failures were the supplementary index and split, regexp index, string search, string replace, and Tcl 8.6 surrogate round-trip tests.

As a native control, each of Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 printed 2 for `puts [string length {é}]` piped under `C`, and 1 under `C.UTF-8`.

Using the shared pinned Tcl witness and UTF-8 subprocess runner at `927807670` cleared four failures. The remaining test compared Latin-1 bytes from the VM's captured stdout with UTF-8 bytes from the reference interpreter. Candidate `d19d94841` configures the VM's stdout to UTF-8 before running the unchanged witness.

```sh
for locale in C C.UTF-8 POSIX; do
    env LC_ALL="$locale" LANG="$locale" TCL_LSP_REQUIRE_TCLSH=1 \
        cargo test --locked -p tcl-vm --test cross_version_vars_e2e
done
```

All 44 tests passed in each locale with the five pinned Tcl wrappers on PATH, for 132 passes. Both local gates and PR review remain pending on `codex/2.2.8-15-3015`.
