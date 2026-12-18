# Validation: #3185 (#3174 C337), merged as 5f2833b8, compared with base 821877b7

The validator was Sonnet. The steward spot-checked the LSP diagnostics on a CRLF, UTF-8 and emoji edge file (identical between the two builds) and the `tcl symbols` nondeterminism.

**Verdict: PASS** for the speed-up and the CLI output. The LSP hover and definition comparison over the edge files did not finish.

## Performance
CPU seconds for `tcl diag`, debug builds, median of 3 alternating runs:

| File | Base | Merged | Change |
| --- | --- | --- | --- |
| httpd | 8.88 | 7.41 | -17% |
| clay | 21.27 | 19.48 | -8% |
| tool | 14.35 | 12.39 | -14% |
| practcl (tcl9.0) | 86.07 | 57.33 | -33% |

- LSP first diagnostics on httpd: merged is about 3–5 s faster, and the output is byte-identical.
- The results agree with chunk 17's replay.

## Equivalence
- `tcl diag --json`, exit status and `tcl symbols` agree on 262 of 263 files. The files are 246 from tcllib and tests, plus 17 hand-crafted edge cases: CRLF, a lone `\r`, BOM, invalid UTF-8, emoji and CJK, tabs, multi-line words, and unterminated words at EOF.
- The one exception, `doctools/api.tcl`, is in `tcl symbols` only. The output order changes from run to run on both binaries, which predates this PR. It is filed as #3192 (C350).
- There are no panics.
