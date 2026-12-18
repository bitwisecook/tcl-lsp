# C347 deferred ensemble configuration

[Issue #3188](https://github.com/bitwisecook/tcl-lsp/issues/3188) is a regression from #3061. The fail-first regression at `fe09052d1` from `c994f2ebc` failed in three cases and passed the two synchronous controls. [Fail-first output](red.txt)

The native matrix covers `after idle`, `after 0`, `fileevent`, zero and negative `time` counts, an empty-argv `foreach`, and synchronous controls. All seven ensemble-capable pins rejected the uninstalled key. Tcl 8.5.19 rejects the `-parameters` option, and the six newer pins preserve both restrictions when the body never runs. Tcl 8.4.20 rejects the unavailable ensemble or `dict` command. The synchronous controls return `x` on all participating pins. [Native matrix](native.tsv)

Run `python3 replay-native.py /path/to/verified/native-replay /tmp/c347-native-fixtures` to recreate the cases and tabular output using the current and archive references from chunk 07's pinned Tcl replay.

The submitted repair keeps deferred scripts possible: a later callback may change the map, so its possible writes can invalidate earlier proof but cannot supply new keys or definitely clear restrictions. The deferred-restoration probe in the initial red receipt captured that existing conservative behaviour. The final regression uses a proven skipped `time` body to require preservation of earlier map evidence. The `foreach` handler now marks an unknown iteration as possible, which preserves the existing definite clear in a literal-true `if`. [Focused green output](green.txt)

Across all eight Tcl pins, `time` without a count executes once. A positive `010` executes either eight or ten times according to the release. Both `-010` and `0` leave the counter unchanged. The registry checks whether all grammars agree that execution occurs, even when they parse different counts. [Count fixture](time-counts.tcl) · [Native results](native-time-counts.tsv)
