# #3067 independent preparation after #3064

`3f724268fa11be9277f89d309c4414dc5de0cf4a` merges `618ac3d0f` into
published #3067 head `827453cd3ed9382c0a650fa12b8188b190e4f7e7`. It is on
`codex/2.2.8-13-2984-sync`. The candidate and incoming merge paths are
disjoint, the preview is clean, and the stable patch ID remains
`2637575c08a2d6c108220f92025a3b129a832537`. The earlier local gates carry
under Q05.5.

On the prepared head, fresh TclVM matches all 11 C89 cases. Both engines
match the five pinned Tcl shells on all 60 compiled exception and
cancellation comparisons. All five CLI freshness probes pass, along with
112 TclVM command-control cases and 13 standalone error tests.

- [C89 replay](pinned.log) and [compiled exception controls](compiled-controls.log)
- [CLI freshness](fresh-probe.json)
- [TclVM tests](vm-focused.log) and [standalone command tests](runtime-focused.log)
- [Earlier local gates and review](../resume-827453cd/)

The published PR head stays at `827453cd3`. Recheck the current base,
required checks and exact review at the authorized turn after #3065,
then clean-build and replay the actual merge.
