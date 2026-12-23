# #3237, #3239, #3236, #3238 (C358, C360, C357, C359): chunk 01

One cause: the CFG builder asks the registry about the command as written,
not about the builtin a rename or alias makes it reach.

`programs/` holds 142 programs; `replay.py BIN OUT.json programs --tcl
8.4,8.5,8.6,9.0,9.1 --generic` runs each beside its `tcl opt` rewrite and
compares stdout, stderr and exit status under the pinned Tcl releases.

Baseline on a fresh build of `rust` `ccf302b48`: 704 of 1,420 rows match
(142 programs, five releases, two profiles). The rows of #3230, #3229 and
#3235 stand at 1,944 of 2,040.
