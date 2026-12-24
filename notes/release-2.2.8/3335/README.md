# #3335, #3349, #3305, #3311, #3314, #3389 and #3160: globals read in other bodies, and loops that may not run

[PR 3384](https://github.com/bitwisecook/tcl-lsp/pull/3384), merged as `87e5bca46` (head `1108933fb`). #3160 (C323) needed no change of its own; it was rechecked on the same build.

**Merged replay:** `replay.py TCL TCLSH_DIR SET` compares each program with its `tcl opt --profile full` rewrite on Tcl 8.4 to 9.1.

| Set | Runs | Wrong on `62b1b7eb7` | Wrong on `87e5bca46` (from-scratch build) |
| --- | --- | --- | --- |
| `filed`, the forms of the six issues | 160 | 125 | 9 |
| `globals.json` | 8,550 | not run | 10 |
| `loops.json` | 4,610 | not run | 0 |
| `colons` (#3160) | 3,680 | not run | 0 |

- **The 9 of `filed`:** `3349-4` (`[set \x3a:g]`) is the escaped name of #3383. `3349-1c`, a link made in a top-level `catch`, is not a filed form; it is on #3401.
- **The 10 of `globals.json`:** the escaped names of #3383.
- **#3305:** its filed forms were already right on `62b1b7eb7` (#3360); v2.2.7 gets all 15 runs wrong.
- **Suites on the head:** `tcl-compiler` and `tcl-cli` 11,489 pass and 2 fail: `an_operand_that_is_nan_keeps_its_error` (#3360, wrong expectation on 8.4) and one test that fails only in the parallel runner used. `make rust-check` passes; `make prep-pr` last ran on `17c56c529`. CI passed 32 checks and skipped 12.
- **Cost:** 524 of 524 rewrites kept on the repository's Tcl files; tcllib 2.0 goes from 1,873 to 1,871, both O109 and both correct.
- **Review:** Codex found nothing on the head.
- **Issue verification:** [#3335](https://github.com/bitwisecook/tcl-lsp/issues/3335#issuecomment-8016315603), [#3349](https://github.com/bitwisecook/tcl-lsp/issues/3349#issuecomment-8016316330), [#3305](https://github.com/bitwisecook/tcl-lsp/issues/3305#issuecomment-8016317109), [#3311](https://github.com/bitwisecook/tcl-lsp/issues/3311#issuecomment-8016317796), [#3314](https://github.com/bitwisecook/tcl-lsp/issues/3314#issuecomment-8016318419), [#3389](https://github.com/bitwisecook/tcl-lsp/issues/3389#issuecomment-8016319017), [#3160](https://github.com/bitwisecook/tcl-lsp/issues/3160#issuecomment-8016319694).
