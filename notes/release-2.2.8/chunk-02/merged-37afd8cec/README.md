# Replay of PR #3414 after its merge

`rust` `37afd8cec280e4b83105a5b10300415b1d4859b9`. The binary is a clean build of `77431d2479`, whose tree is the same.

- `replay.py BIN` runs the repro of each issue: 28 programs, before and after `tcl opt`, against tclsh 8.6, and 17 diagnostic cases.
- `replay.txt` is its output: all as expected. v2.2.7 fails on all 13 issues.
