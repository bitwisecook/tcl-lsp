# #2942 registry alias pairs and #1796 frame reach

The [frame-alias fixture](repros/frame-alias-controls.tcl) preserves the three procedure shapes from [#1796](https://github.com/bitwisecook/tcl-lsp/issues/1796) and adds a second same-frame alias pair with computed source and destination names. Tcl 8.4.20, 8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 all exit successfully with empty stderr and this output.

```text
embedded 1
same-frame 1
wrapper-distance 2
computed {3 4}
```

Run `tclsh9.0.4 notes/2942/repros/frame-alias-controls.tcl` and repeat with the pinned releases. The [dispatch controls](repros/frame-alias-dispatch.tcl) exercise a late alias to `uplevel`, retargeting that alias to the current frame, constructed command lists with dynamic frame selection, and an alias to `eval` around computed `upvar` pairs. All eight reference builds exit successfully with empty stderr and this output.

```text
late-alias selected
same-frame-alias original
constructed-caller selected global
constructed-same-frame original global
constructed-global original selected
computed-alias {4 4} {3 5}
```

The [minimal wrapper](repros/relative-wrapper-depth.tcl) prints `2` under all eight references. An exploratory replay on a fresh `fb95256f8` build from the #2943 worktree reproduced three changes in `tcl opt --profile full`. O100 folds the wrapper's return to `1`. O126 drops `set local 1` after the embedded alias and `set right 4` after the computed alias. The combined program prints `embedded 0`, `wrapper-distance 1` and `computed {3 2}`, where Tcl prints `embedded 1`, `wrapper-distance 2` and `computed {3 4}`. The same-frame result stays `1`.

For both failing scripts, the generic and five release-specific rewrites change stdout under all eight references, with the original exit status, Tcl result and stderr preserved. All 48 dispatch-control comparisons match. Use `tcl explore --dialect tcl9.0 --show opt --json` on the two cases to see the responsible rewrites. The shared #1796/#2942 worktree at `fb95256f8` is ready for the fail-first replay.
