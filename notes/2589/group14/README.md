# #2589 — group 14

Owner: group 14 agent. Fresh debug server built from rust 79857da2 (+ the #2584 lens-only change), LSP 0-based.

## Exact source (exact.tcl), References at `method StartBrowser` (1:11)

`--language-id tcl8.6` and `tcl9.0` (also a `# tcl-lsp: dialect=tcl9.0` directive) give the same three locations:
1:11 decl, 9:37 (`namespace code {my StartBrowser …}`), 10:22 (`[self object] StartBrowser`).
Missing: 5:30 `[list [self] StartBrowser …]`, 6:57 `[list [self object] StartBrowser]`, and under 9.0
7:… `callback StartBrowser`, 8:… `mymethod StartBrowser`.

## Oracle (oracle.tcl; tclsh 8.6.18, 9.0.5, 9.1.0 agree)

For the reporter's uppercase (unexported) `StartBrowser`, `[list [self] M]`, `[list [self object] M]` and even the
direct `[self object] M` all fail when run: `unknown method "StartBrowser": must be destroy, go or start`.
`callback M` / `mymethod M` (9.0, 9.1) reach the unexported method. For an exported `start`, every form runs.

So the two list-built positions are correctly not references for the exact uppercase source. With the method
renamed to `startBrowser` (exported) both list forms are counted on 8.6 and 9.0 (5:30, 6:57).

## Remaining gap

Under 9.0 a `callback`/`mymethod` builder counts only when its value reaches a registry callback slot directly
or through one stored variable consumed later (slot-stored.tcl: `after 10 [callback SB a]` 3:27 and
`set cb [mymethod SB b]; after 10 $cb` 4:25 count; `set cb2 [callback SB c]; return $cb2` does not).
Definition at the unconsumed or returned builder word returns 0 locations. The builder can only name a method
of the current object, so its method word is a reference wherever the value goes.

8.6: `callback` is never counted (9.0+ only). `mymethod` resolves through the registry's Tcllib `oo::util`
route; tclsh 8.6.18 with `package require oo::util` 1.2.3 runs `mymethod StartBrowser a` (ooutil86.tcl prints
`SB a`), so counting it under 8.6 follows the registry's package model.
