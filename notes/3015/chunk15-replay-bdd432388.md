Fixed by #3509, merged as `bdd432388`. Replayed on a clean build of that merge, in its own worktree and target directory.

`cross_version_vars_e2e` with `TCL_LSP_REQUIRE_TCLSH=1` and Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 installed:

| Locale | Merge | Before (`113a5c631`) |
| --- | --- | --- |
| `C` | 44 of 44 | 39 of 44 |
| `POSIX` | 44 of 44 | not run |
| `C.UTF-8` | 44 of 44 | not run |

The five failures before the fix are the supplementary-character index, regexp, search, replace and surrogate round-trip tests that C161 records.

