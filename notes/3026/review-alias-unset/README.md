# Search invalidation when unsetting through an element alias

[Repeat review](https://github.com/bitwisecook/tcl-lsp/pull/3068#discussion_r4952359320) found that standalone cancels a search when an element is unset through an alias on Tcl 8.x. The new regression at `30eae4358` also shows that TclVM preserves the search in that case on Tcl 9, which does recover the parent array and cancel the search.

The vector verifies both unset spellings and the physical entry count while the alias still holds the undefined element. The 16 native file/stdin comparisons on `575c5adcc` show standalone red on the eight Tcl 8.x cases and TclVM red on the eight Tcl 9.x cases. [Raw fail-first rows](red.json)
