# Search invalidation when unsetting through an element alias

[Repeat review](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4952359320) found that standalone cancels a search when an element is unset through an alias on Tcl 8.x. The new regression at `30eae4358` also shows that TclVM preserves the search in that case on Tcl 9, which does recover the parent array and cancel the search.

The vector verifies both unset spellings and the physical entry count while the alias still holds the undefined element. The 16 native file/stdin comparisons on `575c5adcc` show standalone red on the eight Tcl 8.x cases and TclVM red on the eight Tcl 9.x cases. [Raw fail-first rows](red.json)

The expanded regression also exercises a compiled proc with a local array and scalar-looking alias. Both products at `7cd2bc8f9`, based on `rust` `c9321c731`, now match all 96 runtime comparisons across eight Tcl references. They distinguish explicit element unsets from alias unsets using the existing Tcl hidden-array release rule. Standalone and TclVM both retain the physical entry while an alias still names it. [Product matrix](replay.json) · [Portable replay runner](../replay.py) · [CLI](cli.json) · [Settled LSP search](lsp-search.json) · [Settled LSP statistics](lsp-statistics.json)

Both `make prep-pr` and `make rust-check` passed on `7cd2bc8f9`. The gates ran all 30 smoke tests and confirmed WASM backing for 393 core commands. The disjoint #3058 analyser changes merged into the PR head `ea519f550` under Q05.5. [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49899348159) · [Review reply](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4952878145)

Fresh product binaries on the exact PR head `ea519f550c6506496d9deeacf0ff0f0305620790` repeat all 96 runtime comparisons, ten CLI checks and two settled LSP checks. All 1,063 standalone tests and 71 focused TclVM tests passed on the same head. Both review threads are resolved and Codex's repeat review completed with zero findings. [Exact-head receipt](published/) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3068#issuecomment-7785051611)
