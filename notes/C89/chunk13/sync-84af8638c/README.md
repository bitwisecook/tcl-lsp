# #3067 preparation after merged #3065

`84af8638c499ef5ef8a0716b89dfe3ab9e5c2d48` merges the actual #3065
merge `6e5ae1c5f7a00fb54a97c923b267d56e8ca83720` into gated
`e92bbb4d79860f8d6c6e3d981e1f83228b144d95`. The four incoming files
are disjoint from the five #3067 paths. The merge preview and resulting
tree agree, and the stable patch ID remains
`2637575c08a2d6c108220f92025a3b129a832537`. Both local gates and all
30 smokes from the overlapping #3212 sync carry under Q05.5.

[Previous exact local gates and pinned replay](../sync-e92bbb4d7/) ·
[Merge provenance](rust-base.txt) · [Incoming files](incoming-files.txt) ·
[#3067 files](candidate-files.txt) · [Patch ID](patch-id.txt)

The prepared checkpoint is pushed on `codex/2.2.8-13-2984-sync`.
Fresh replay on the successor base is running. #3067 keeps the
previous PR head `827453cd3` until its authorized turn.
