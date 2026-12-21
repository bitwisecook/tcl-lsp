# #3212 eligible head after #3205

[PR #3212](https://github.com/bitwisecook/tcl-lsp/pull/3212) publishes
`c32a65d148e26226592e12a9ed1af72ac4112ed0` on actual
`rust` `acd5cf0830eb0b54b9d4c3f36d87e58ff4de6364`.
A00.70 accepted #3205's clean replay and opened this turn. Its seven
incoming files are disjoint from the 12 #3212 paths, the tree equals
the clean merge preview, and the stable patch ID is unchanged.

Both local gates and all 30 smokes passed on the earlier overlapping sync
`2d7d7ff65`. That evidence carries under Q05.5. Fresh products on the
published head matched all 77 #2958 cases and all 65 #3064 controls from
the five pinned Tcl shells. All five CLI freshness checks, 223 compiler
codegen cases, 18 CLI compile verbs, 37 TclVM CLI cases and ten focused
VM cases passed. The live five-release bytecode comparison also retained
the three exact Tcl 9.1 layout witnesses.

- [Local gate receipts](../sync-2d7d7ff65/)
- [#2958 replay](pinned-2958.log) and [#3064 controls](pinned-3009.log)
- [Fresh CLI](fresh-probe.json) and [bytecode comparison](bytecode-compare.txt)
- [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50886788430)
- [Exact review request](https://github.com/bitwisecook/tcl-lsp/pull/3212#issuecomment-7924817357)
