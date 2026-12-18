# Validation: #3194 (#3188 C347), merged as 2f0d5f22, compared with base c994f2eb

Validator: Sonnet. The steward spot-checked `after_idle` (merged 1 W001, base 0; tclsh errors) and `if1` (both builds 1 W001; tclsh succeeds).

**Verdict: PASS.**

## Deferred bodies now flag W001
- `after idle`, `after 0` and `after 10`, `fileevent`, `chan event`, `time … 0` and `time … $n` now flag W001, matching tclsh. So do both issue repros (`-subcommands` and `-parameters` inside `foreach $::argv`). The LSP agrees.

## No new false positives
- `time {…}`, `time {…} 1` and `time {…} 3`, `eval`, `uplevel #0`, `namespace eval` and plain top level are unchanged.
- `if 1 {…}`, `catch {…}`, literal `foreach`, `dict for` and `while 1 {…; break}` still give W001 where tclsh succeeds. That was the same on base, and it is the conservative bound of C242, so it is not filed.

## Corpus, panics and parity
- 158 tcllib files with `tcl diag`: 0 differences, and W210 and W140 are unchanged. Four files timed out on both debug builds.
- No panics.
- `runtime/rust` parity does not apply, because no test vector was added.
