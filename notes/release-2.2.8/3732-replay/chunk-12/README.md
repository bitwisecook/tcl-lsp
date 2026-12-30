# Replay of #3732 on merged `rust` a059a8b845, chunk 12

2026-12-30. Both runtimes were built from a clean checkout of the merge and compared with tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

| Issue | Checked with | Result | Verdict |
|---|---|---|---|
| #3645 | the event script; first and second call, release build, best of 15 | The script reports the error, as tclsh does. First `string length` 24.9 ms at 12c4a3cd8f, now 0.22 ms; first `dict get` 32.1 ms, now 0.07 ms | fixed |
| #3647 | the issue's program | right on all five releases, in both runtimes | fixed |
| #3650 | not run here | waits for the steward's manual Windows run | open until then |
| #3653 | the programs of all seven parts, 11 files | right on all five releases, in both runtimes | fixed |
| #3000 | the audit's fixture, and C67 with a known length | every result and message is right. Two value types differ, see below | fixed, if those two are accepted |
| #2998 | the 11 suites of C29 and C30, 51 runs on the five releases | at 32922c361, 50 of the 51 differed from C Tcl in their failures or had no summary. Now all agree but for what is listed below | fixed, but for #3738 |

## Left

- **#3738, new, a regression from v2.2.7:** with `TCL_LIBRARY` naming the library of Tcl 8.5, `clock format`, `scan` and `add` fail in `tclvm`. It shows in `tcltest.test` of 8.5. Chunk 12 repairs it.
- #2998, `encoding-24.20` and `24.21` (9.0, 9.1): when `encoding convertfrom` or `convertto` gets options but no data, C names the command `::tcl::encoding::convertfrom` in its message, we `encoding convertfrom`. v2.2.7 does the same.
- #2998, `encoding-15.2` and `15.3` (8.4, 8.5): `string bytelength` of a null character that went through `identity` counts the bytes of C's internal form.
- #2998, `tcltest-14.1`: a limit of the harness. The test starts `info nameofexecutable` itself, and a bare `tclvm` is 9.0.
- #3000, only `::tcl::unsupported::representation` shows them: on 8.6 the result of `string replace` on byte arrays already has a string representation (C66). On 9.0 and 9.1 a list keeps its type after `string replace` has replaced all of it, where C makes it a string (C67).
- The script of #3645 on 8.4: `errorInfo` holds the script's error, where C then puts the failed call of a missing `bgerror`. v2.2.7 does the same. Not part of the issue.
- #3647 on 8.4 and 8.5, where the command does not exist: `run_script` prints an uncaught error as `error: MESSAGE`, without `errorInfo`. That is the example program's own format.

## Files

- `replay.py` runs `programs/` in tclsh and both runtimes; `replay.txt` is its output.
- `first-error-time.py`, `.tsv`: the times for #3645.
- `sweep.py`, `results.jsonl`, `totals.py`, `totals.tsv`: the suites of #2998 in `run_test`, as in `notes/2998/chunk-12`. Its child interpreters are 9.0, so `env`, `tcltest` and `encoding` fail there on other releases.
- `tclvm-suites.py`, `.tsv`: those three suites, and 9.1's `binary` without the memory limit, in `tclvm` with children of the right release.
- `clock-with-library.tcl`: the program of #3738.
