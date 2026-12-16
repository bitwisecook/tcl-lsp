# Additional Tcltest completion-route controls

Fresh settled LSP on `19a036f` reports W210 on `caught` when the
empty trap prefix handles the default, valid errorcode. The corresponding
Tcltest case passes on Tcl 8.6.18, 9.0.5 and 9.1.0. The control passes
a malformed errorcode list. Tcl skips the trap and its cleanup read of
`missing` fails. The LSP warning on that control is expected. The
trap selector needs evidence that the errorcode is a valid list.

The constant-true loop with a local continue reports W241 and a
W210 after the loop in the settled LSP probe. The native command-limit
control runs in a child interpreter and reaches its limit before
setting the post-loop variable on Tcl 8.5.19 through 9.1.0. The exact
Tcltest witness timed out without output under Tcl 8.4.20 as well.
The ordered replay needs termination evidence for the back edge.

The steward is reviewing the shared completion boundary in Q02.7.
[Trap probe](empty-trap.json) · [Loop probe](repeating-loop.json) ·
[Native command-limit control](native-loop-limit.tcl)
