# 2.2.8 release candidate: replay on 171cd3f04

Source: `rust` 171cd3f0417929366df68a455ad2b93a2590aeb1, frozen for the release. Built on Linux x64 from an empty target folder with `cargo build --locked --release -p tcl-cli -p tcl-lsp-server`; the program reports `tcl 2.2.8-rc.2+g171cd3f0`. Hashes are in `editor/provenance.json`.

`run.sh` repeats the replay of [final-033572f50](../final-033572f50/README.md) with this build. The scripts and fixtures are the ones there.

| Part | Checks | As recorded before | Different |
|---|---|---|---|
| Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 and Jim 0.84 | 417 | 417 | 0 |
| Diagnostics, CLI and language server | 255 | 230 | 25 |
| #940 | 91 | 91 | 0 |
| Completion (#2733) | 78 | 76 | 2 |
| Case file (#2288) | 23 | 23 | 0 |
| Editor | 52 | 50 | 2 |
| Pack in the editor (#2181) | 7 | 1 | 6 |

## The 35 differences

- **#2286, 15 checks, not a fault:** three of its four examples are saved without the lines that load tcltest, so `test` is an unknown command. With `package require tcltest` and `namespace import ::tcltest::*`, as in the reporter's file, all four give no W210.
- **#2286, 10 checks, one new W210:** `test/test.test` of tclopt, line 1089, in two versions of the file on five Tcl releases. `lappend props …` stands under an `if` in a `foreach`, in the body of a test. v2.2.7 warns for the same code in a procedure, but didn't look into test bodies. Accepted for 2.2.8, and named in the release notes (#3743).
- **#2181, 6 checks, better:** the false W210 on `x`, which one body sets and the next one reads, is gone. The colours are the same.
- **#2242, 2 checks, better:** the hover of a command from a pack shows its arguments and subcommands.
- **#2733, 2 checks, better:** `string le` in a method completes to `length` in a file for Tcl 8.4 and 8.5 too, as it did for 8.6 and later.

## Reports from other people closed since 20 December

`later.py` checks the examples of #2290, #3137, #3227, #3546, #3582 and #3741 with this build. All are right (`later.txt`). #3741 is still open; the maintainer closes it. #2577, #2559, #3203, #3739 and #3742 are open and not part of 2.2.8.

## Everything else on this commit

- **CI with the full tests and the native builds:** [run 53021781204](https://github.com/bitwisecook/tcl-lsp/actions/runs/53021781204) is green: all test jobs, and 28 builds, four programs for each of seven platforms (macOS and Windows on Arm and Intel, Linux on x64, Arm and RISC-V). One macOS job got no machine at first and was run again.
- **GitHub Pages:** the deployment of fad9e09c7c, which has the same code, is green.
- **The steward's program sets:** `program-sets.txt`, with 00349056b5 (`j9`) beside the candidate. The results are those of 63039a618b, apart from the timing test `tm` that differs from run to run.
- **JetBrains:** `make test-jetbrains`'s Gradle tests, 98 tests, no failure.
- **Issues:** 79 open, none with "(2.2.8)" in the title.
