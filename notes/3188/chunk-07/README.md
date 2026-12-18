# C347 deferred ensemble configuration

[Issue #3188](https://github.com/bitwisecook/tcl-lsp/issues/3188) is a regression from #3061. The fail-first regression at `fe09052d1` from `c994f2ebc` failed in three cases and passed the two synchronous controls. [Fail-first output](red.txt)

The native matrix covers `after idle`, `after 0`, `fileevent`, zero and negative `time` counts, an empty-argv `foreach`, and synchronous controls. All seven ensemble-capable pins rejected the uninstalled key. Tcl 8.5.19 rejects the `-parameters` option, and the six newer pins preserve both restrictions when the body never runs. Tcl 8.4.20 rejects the unavailable ensemble or `dict` command. The synchronous controls return `x` on all participating pins. [Native matrix](native.tsv)

Run `python3 replay-native.py /path/to/verified/native-replay /tmp/c347-native-fixtures` to recreate the cases and tabular output using the current and archive references from chunk 07's pinned Tcl replay.

The submitted repair keeps deferred scripts possible: a later callback may change the map, so its possible writes can invalidate earlier proof but cannot supply new keys or definitely clear restrictions. The deferred-restoration probe in the initial red receipt captured that existing conservative behaviour. The final regression uses a proven skipped `time` body to require preservation of earlier map evidence. The `foreach` handler now marks an unknown iteration as possible, which preserves the existing definite clear in a literal-true `if`. [Focused green output](green.txt)

Across all eight Tcl pins, `time` without a count executes once. A positive `010` executes either eight or ten times according to the release. Both `-010` and `0` leave the counter unchanged. The registry checks whether all grammars agree that execution occurs, even when they parse different counts. [Count fixture](time-counts.tcl) · [Native results](native-time-counts.tsv)

On candidate `f20c6a8e89f42f4a326d12eb406108a863b1f3c7`, both local gates passed with 30 Rust smoke tests. All 19 ensemble e2e tests and both W140 substitution controls passed. Fresh CLI and settled LSP agreed at the exact W001 positions in all 27 pairs across Tcl 8.5, 8.6, 9.0, and 9.1. The positive-count control produced no W001 on either surface. [Gates](candidate/gates.txt) · [Ensemble tests](candidate/ensemble-e2e.txt) · [W140 controls](candidate/w140-e2e.txt) · [Probe matrix](candidate/product.tsv) · [Raw probes](candidate/product/)

The five touched Rust library suites passed 8,830 tests with two existing ignored tests on the exact candidate. The GitHub review completed with zero findings and zero open threads on the same head. [Library suites](candidate/library-suites.txt) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3194#issuecomment-7847860154)
