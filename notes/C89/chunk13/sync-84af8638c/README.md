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
Fresh TclVM matched all eleven C89 cases and all 77 #2958 and 30
#2545 controls. Both runtimes matched the 60 compiled exception cases.
All five fresh CLI profiles, 112 TclVM cases, 13 standalone error
cases, 23 compiler control-flow tests and the typed registry check
passed.

[C89 replay](pinned.log) · [Compiled exception replay](compiled-controls.log) ·
[#2958 controls](pinned-2958.log) · [#2545 controls](pinned-2545.log) ·
[Fresh probes](fresh-probe.json) · [Focused VM tests](vm-focused.log) ·
[Standalone tests](runtime-focused.log) · [Compiler tests](compiler-focused.log) ·
[Registry test](registry-focused.log)

#3067 keeps `827453cd3` as its PR head while #3065 awaits independent
acceptance. At the eligible turn, recheck the actual mainline base,
publish the current sync, and obtain exact CI and review.
