# #3216 alias, lifecycle and coroutine source locations

Candidate `83240ab7552d7be026b910cde2e35704247217cf` builds on published `71a302c8d` and `rust` `1f5eb3ea6`. It answers both open review findings under A00.77.

- Constructor and destructor frames report `<constructor>` and `<destructor>` in both runtimes.
- A same-interpreter alias records the literal operands it forwards against the target's argument vector, at their original index. Prefix words and dynamic values have no location. The entries are dropped after every dispatch, including errors and the `unknown` fallback.
- Each coroutine now has its own argument-location table. With one shared table, an aliased `yield` left the entries of the suspended call in the caller's table and the resumed coroutine panicked. [`coro.tcl`](coro.tcl) fails on that build and passes here.
- Standalone constructor and destructor bodies use the rule methods already used: word 3 of the original call on Tcl 8.6, the last word on Tcl 9. The former `arg_lines` table had no other reader and is removed. [`life.tcl`](life.tcl)
- TclVM no longer reads a shorter aliased definition's last word as word 3 on Tcl 8.6.

## Pinned results

`replay.sh CHECKOUT OUT` compares both runtimes with the five manifest pins (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0). The archived 8.6.16, 9.0.4 and 9.1b0 builds are historical evidence under the 2026-12-20T11:46Z decision and were not available here.

| Control | Result |
| --- | --- |
| Literal uplevel frames | 12/12 |
| Broad source, frame and unknown controls | 142/145; the three are the recorded C107 standalone stderr rows |
| TclOO method locations | 10/10 rows, both runtimes |
| Aliased definition frame, lifecycle names, linked cells, dict ensemble | 10/10 rows each, both runtimes |
| Aliased definition prefixes | all 8.6, 9.0 and 9.1 rows match; the 8.4 and 8.5 rows have no TclOO |
| Tailcall callers | TclVM matches every row |

## Differences that remain under C106

The fixtures and both outputs are in [`residuals/`](residuals/native-and-product.txt).

- `tailcall-callers`: standalone reports the issuer's `tailcall` command, not the caller.
- `coroutine-source`: standalone reports `source` on file entry after a yield. This was already recorded.
- `oneblock`: a definition script passed as `def {…}` through an alias keeps a file location in both runtimes. C Tcl has none, because word 2 is outside the original call.
- `scripts`: TclVM reports the alias call's line for a literal `eval` body run through an alias.
- `unknown`: TclVM reports `eval` for a literal that the `unknown` procedure evaluates with `uplevel`.
- `coro_direct` and `continued-word`: on Tcl 9 both runtimes report one line too few for a body word that follows a backslash-newline inside a braced procedure body. The collapsed continuation is not counted.
- `err`: both runtimes word the usage of an aliased `method` call differently, and TclVM accepts extra `method` arguments. These are dispatch rows, not frames.
