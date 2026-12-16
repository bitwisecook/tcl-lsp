# The repeating loop and reachable-break controls

The fresh settled LSP result from `3df2326` reports W241 for the
guaranteed repeating loop. It also reports W210 on the unreachable
read after that loop and on the missing read after a reachable break.
The break control passes in all five pinned Tcl shells when tcltest
expects the missing-variable error.

Q02.7 approves reusing the existing lexical loop-termination check
for the unreachable read. The reachable-break control keeps its
W210. The valid and malformed errorcode trap controls in the parent
directory are deferred to the post-RC follow-up.

[Exact red probe](red.json) · [Break control](reachable-break.test)
