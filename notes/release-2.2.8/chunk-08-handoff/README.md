# Chunk 08 handoff, 2026-12-24

Copied when the maintainer stopped all work. The board section `### 08` has the state and the next step of each PR. Paths in the scripts (`/home/user/w3006`, the scratch folder `S`) are those of the old session: change them first.

## `optimiser/`: original program against `tcl opt` output

`X.py TCL PROFILES VERSIONS [-v]`, with TCL as a full path; `ONLY=D python3 dn.py …` picks cases by prefix. It prints `BAD` lines and a count, and needs `~/.local/bin/tclsh8.4` to `9.1`.

| Script | Cases | For |
|---|---|---|
| `run.py` | `cases.py`, 236 | #3085, #3169, #3287 |
| `nx.py` | `cases_nx.py`, 49 | #3293, #3294 |
| `ch.py`, `tw.py` | 10 and 9 | #3293, trace names in #3294 |
| `id.py`, `cc.py` | 45 and 9 | #3262, #3282 |
| `tr.py` | `cases_tr.py`, 24 | #3385 |
| `nb.py` | `cases_nb.py`, 12 | names taken over inside a nested body; B10 and B12 are #3450 |
| `dn.py` | `cases_dn.py`: D, E, K | #3381, now with 01 |
| `dn.py` | `cases_dn.py`: F, 15 | #3340 |
| `corpnx.py`, `corptw.py` | `corptw.py STRIDE` | compares two binaries on real Tcl files |

## `editor/`: PRs 3234 and 3245

Raw JSON-RPC drivers for completion (#3019), rename (#3017, #3248) and the peer-write test of #3006, and the programs the reviews used. They are work files, not polished: read one before you run it.

## `gates/`

`env.sh` (source it from the worktree root), the gate scripts and their results. `gates21.sh` is the full local run; its `.out` is the last one, stopped during `tcl-cli`. `gates7.sh` is for PR 3234 and `gates8.sh` for PR 3245. `wb.py` edits the board section.

A `target` folder grows to 24 GB, and the disk allowance holds two of them.

## `pr-text/`

`pr3293.md` is the new body for PR 3418: put it in when `claude/2.2.8-08-3293-next` is pushed, with the numbers of that head. `pr3385.md` and `pr3340.md` are the bodies of PRs 3430 and 3438 as posted. `b3234.md` and `b3245.md` are older texts; both PR bodies need a rewrite.

## `lab/`

iRules for the `LAB:` list in the board section: `a` (#3340), `b` (#3293), `c` (#3294), `d1` to `d3` (#3393). None was run on a device.

## Added after the stop

`optimiser/exec_traces.py` is #3456, `lab/d2` and `d3` are #3457, `editor/completion_3458.py` is #3458 and `editor/references_3459.py` is #3459.

## Added for the two final pull requests

`optimiser/batch.py TCL SET…` replays case sets under every installed `tclsh` and compares the output of the original with the optimised script. New sets: `cases_3441.py`, `cases_3441b.py`, `cases_3441c.py`, `cases_3456.py`, `cases_3495.py`, `cases_3496.py` and `cases_switch.py` (#3508). `optimiser/corp.py OLD NEW STRIDE [OFFSET]` compares two binaries on real Tcl files.

`editor/completion_cases.py SERVER CASEFILE` prints the completion labels for each case in `3278.txt` and `3278b.txt`. `editor/semantic_tokens.py SERVER FILE` lists the semantic tokens (#3227) and `editor/rename_one.py SERVER FILE NEEDLE NEWNAME` applies one rename (#3511).
