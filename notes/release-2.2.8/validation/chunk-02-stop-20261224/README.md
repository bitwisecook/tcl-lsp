# Chunk 02: programs and results at the stop of 2026-12-24

Copied from the chunk's scratch folder when the maintainer stopped all work. The current state and next steps are in section 02 of `WHITEBOARD.md`. The scripts hold absolute paths of the old session (`S=`, `B=`, the binary names); set those first. `v227`, `prC6` and `ei/tclR` are builds of v2.2.7, `rust` before #3295, and PR 3391 at `eacf75bc67`.

| Folder | Content |
| --- | --- |
| `3295/` | `ixn.py VER name=BIN…`: 1,974 programs per release. `ixn-9.0.txt`: 550 wrong before, 6 with the fix. `g.py VER`: 2,700 `subst` programs for Codex's finding 5044221040. `subst-8.6.txt`: 370 wrong before, 166 now, none worse, and none of the 166 uses a flag. The 9.0 run was stopped. |
| `3337-3368/` | `genx.py VER` and its results per release (about 8,070 programs): no regression |
| `3358-3390/` | `m.py`, `n.py`, `corp.py`: generated iRules; `an.py`, `ca.py`: compare |
| `3372/` | `esc.sh BIN VER` with `esc.txt` (54 programs), results of `096dea3e8e` on five releases; `dir2.py dN.txt VER BINS`; `tcl-cli-partial.txt`: the CLI suite up to the stop |
| `3290/` | programs for the parked #3290 branch |
| `gates/` | gate scripts, `replayB.sh` (clean replay), `wb.py` (edits section 02 of the board) |
| `pr-bodies/` | PR 3402's body and the scripts that write the bodies of PRs 3391 and 3414 |
| `filed/` | programs behind #3463 to #3471, and the text of those issues (`file.py`) |
