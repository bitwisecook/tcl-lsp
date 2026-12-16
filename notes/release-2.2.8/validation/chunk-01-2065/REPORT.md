# Chunk 01 post-merge replay: #2065 (C243 qualified shadows, C244 bare interp aliases), PR #3048

## Verdict: PASS for the replay (0 differences). 3 new findings on my own controls, none a regression of a recorded result.

All comparisons against the recorded `536b4367` JSON are identical. My four-plus extra controls found two false-positive/negative classes and one hover defect, listed below. Triage them; the replay verdict does not depend on them.

## Build under test
- Worktree `/home/user/rc`, HEAD `8fd3a91910e491555a81da4e7985c765c16b0ff7`, contains `2ae59130` (PR #3048 merge); `git status` clean (tracked files); nothing was rebuilt or modified.
- `/home/user/rc/target/debug/tcl`: mtime 2026-12-16T19:45:01Z, `tcl --version` = `tcl 2.2.7-284+g8fd3a919` (version string still says 2.2.7, as on `rust` at this commit).
- `/home/user/rc/target/debug/tcl-lsp-server`: mtime 2026-12-16T19:43:37Z.
- Freshness: both binaries are newer than the newest source in the rc worktree (`rust/tcl-vm/src/interp.rs`, 19:42:19Z). The probe's own `--require-fresh` check measures against the tcl-lsp checkout, so I measured the rc tree separately in `run.py`.
- tclsh pins: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.
- Positions: everything below labelled `L:C (0-based)` is LSP or the probe's line0/col0; `(1-based)` is CLI text. The recorded JSON and results.json store `[code, line0, col0]` (0-based) for both CLI and LSP.

## Counts
| check | result |
|---|---|
| 11 fixtures + 8 own controls under 5 tclsh (95 runs) | 95/95 exit 0, empty stderr |
| tclsh output of the 11 fixtures vs recorded (55) | 55/55 identical |
| Original 15 (3 fixtures x 5 profiles): CLI / settled LSP / hover / definition vs recorded | 15/15, 15/15, 15/15, 15/15 |
| Namespace controls 40 (8 fixtures x 5): CLI / settled LSP vs recorded | 40/40, 40/40 |
| CLI == LSP within a pair | 50/55; the 5 exceptions are `qualified-command-move-control` (CLI has W123 at 7:17 (0-based), LSP omits it), identical to the recorded result and tracked as #973 |
| README alias hover checks (local call must not show `::list` alias; definition at LSP 1:9 (0-based); global call still shows alias), 5 profiles | 5/5 |
| Diff vs recorded (any difference) | 0 |

Key positions confirmed (all 0-based, line:col): qualified-shadow W138 only at 3:22 (the `::format %b` global call) on 8.4/8.5 and none for the namespace-local call at 2:25; qualified-global-shadow only W113 at 0:5 (no W138); bare-shadow-control W138 at 4:22 on 8.4/8.5; qualified-binary-shadow W202 at 3:29 on 8.4 only; implicit-parent W138 at 3:22 on 8.4/8.5 only; bare-alias-namespace-control no diagnostics on any profile. Hover on the local calls is `proc ::n::format {args} {...}` and definition is `::n::format` at 1:5-1:16 (0-based) (qualified-shadow), `::format` at 0:5 (global), `format` at 1:9 (bare), as recorded.

## Own controls (`controls/own-*.tcl`, tclsh ground truth identical on 8.4/8.5 and on 8.6/9.0/9.1 except the catch status 1 vs 0)
A W138 is justified only on lines tagged `;# BUILTIN` (tclsh 8.4/8.5 catch status 1 there) and only on the 8.4/8.5 profiles.

| control | result |
|---|---|
| own-nested-ns-qualified (`proc ::a::b::format`) | correct: no W138 on local call, W138 on `::format` and `a` ns fallback; hover/definition `::a::b::format` |
| own-rename-qualified (`rename ::n::format ::n::fmt2`) | diagnostics correct (builtin W138 after rename). Hover defect, see F3 |
| own-alias-in-ns-qualified-target (`interp alias {} format {} ::n::helper` inside `namespace eval n`) | correct: global placement, no W138 inside n, outside, or in `m`; hover `Alias -> ::n::helper` everywhere |
| own-qualified-in-own-ns, own-relative-qualified-call | correct, no false positives or negatives |
| own-import-shadow | F1 false positive |
| own-import-force-global | F1 false positive |
| own-namespace-delete | F2 false negative |

CLI and LSP agree on every own control.

## Mismatch / finding table
| id | kind | repro (file in `controls/`) | profiles | observed | tclsh |
|---|---|---|---|---|---|
| F1 | false positive W138 (namespace import not modelled) | `own-import-shadow.tcl`: `namespace eval lib {proc format args {return imported}; namespace export format}`, `namespace eval n {namespace import ::lib::format; puts [format %b 5]}` | 8.4, 8.5 | W138 at 7:18 (1-based) / 6:17 (0-based) on the imported call in `::n`. The other two (global, `::m`) W138 are correct. Hover on that call correctly says `proc ::lib::format`, so hover and diagnostics disagree. | prints `imported` |
| F1b | false positive W138 | `own-import-force-global.tcl`: `namespace import -force ::lib::format` at global, then `puts [format %b 5]` and `namespace eval m {puts [format %b 6]}` | 8.4, 8.5 | W138 at 6:14 and 7:32 (1-based) = 5:13, 6:31 (0-based); W113 at 2:10 is correct | prints `imported` twice, rc 0 |
| F2 | false negative W138 (stale local binding after `namespace delete`) | `own-namespace-delete.tcl`: `proc ::n::format ...`, `namespace delete n`, `namespace eval n {puts [catch {format %b 5}]}` | 8.4, 8.5 | no W138 at 5:24 (1-based) = 4:23 (0-based) | catch status 1 on 8.4/8.5 (builtin reached) |
| F3 | hover wrong name after rename | `own-rename-qualified.tcl`: `rename ::n::format ::n::fmt2`, hover on `fmt2` in `fmt2 %b 5` (LSP 5:25, 0-based) | all | hover `proc ::n::format {args} {...}`, definition `::n::format` 1:5; expected `::n::fmt2` (definition arguably the original declaration) | n/a |

I could not build a pre-merge binary (the worktree must stay untouched and no old binary exists), so I cannot say whether F1, F2 and F3 are pre-existing. F1 is probably outside C243/C244 scope; F2 is a direct consequence of per-namespace command tables and belongs to the C243 lifetime theme.

## Reproduce
`python3 run.py` (about 3 minutes, writes `results.json`; scratch under `/tmp/claude-0/s/252694261972/scratchpad/v2065`). Single probes:
`python3 /home/user/tcl-lsp/.claude/skills/tcl-probe/tcl_probe.py diag FILE --tcl-bin /home/user/rc/target/debug/tcl --dialect tcl8.4 --require-fresh --show-suppressed`
and, from a directory holding a copy of FILE, `... lsp diagnostics FILE --settle --language-id tcl8.4 --require-fresh --server-bin /home/user/rc/target/debug/tcl-lsp-server`.
