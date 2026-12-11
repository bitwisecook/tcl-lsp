# 2.2.7 release readiness (externally reported issues)

Release candidate: `rust` 3dfc1c2627 (tcl 2.2.6-1067+g3dfc1c26).

## Re-check of the 25 external issues fixed since v2.2.6

Every issue was re-run on the release-candidate binaries with `tcl-probe --require-fresh`, covering the CLI, the settled LSP and tclsh 8.6/9.0. All 25 are still fixed, with no regressions. The per-issue evidence and controls are in [external-recheck-3dfc1c2627.json](external-recheck-3dfc1c2627.json).

Limits:
- **#2286, #2287 and #2289:** checked here against the quoted snippets. The maintainer has since re-verified all three against the full upstream repositories (georgtree/tclopt@7d18e35 and georgtree/rbc-tk9@f2b9121) on 3dfc1c26: fixed. That check found three ways W210 is masked in tcltest files (#2913, #2914, #2915), plus #2911 (W140 inside `[...]`) and #2912 (W210 anchor in tcltest scripts). All five are targeted at 2.2.8.
- **#2181:** checked with a reduced pack. The original 64-command pack and the VS Code/WSL reload trace were not available.

Observations to triage (not regressions of the reported behaviour):
- **#2532 shape:** `use.tcl` gets W210 on `a` with only the pack loaded, although the pack marks arg1 as ParamList. The CLI agrees. Check whether a ParamList argument should bind its names.
- **#2574 shape:** the Tcl 9.0 profile gives no W002 for the global `callback` call, although tclsh 9.0 fails there. The 8.6 profile warns.
- **#2576 case a3 (C10):** a variable that is never set is still silent after `ldset`, whose `upvar` name comes from a loop over a parameter. C214 itself is fixed by #2916 (66d110fabb); C10 is for 2.2.8.
- **#2242:** hover on a pack command returns nothing without a `hover {}` block. Unrelated to the arity fix.

## Open external issues

- #2117: moved to 2.2.8.
- #2290: C214 fixed by #2916; the issue stays open (364/501 are clean only because FromTo's payload is computed). Status comment posted.
- #2559: ships in 2.2.7, off by default. A status comment has been posted.

## Merged for 2.2.7 after the re-check

- #2910 (3dfc1c2627): libtommath for rust-check (CI only).
- #2916 (66d110fabb): C214, W210 after an unseen caller-frame write sets only the names it spells.
- #2577: not reproduced. The reporter has been asked for a full file and setup.
- #2733: partly fixed. The remaining contexts are planned for 2.2.8.
