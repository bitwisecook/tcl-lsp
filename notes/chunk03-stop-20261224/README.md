# Chunk 03 at the stop of 2026-12-24

The state of each piece of work is in section 03 of the whiteboard. This folder holds what it needs.

- `programs/<set>/`: Tcl programs, replayed in two profiles under tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. `z`, `z4`, `ms`: #3289. `x`, `w1`, `j`, `n85`: #3240, #3273, #3328, #3370 (`n84` never triggers O119, do not use it). `v`: #3386. `both`: #3229 and #3230. `q`, `qe`, `qo`, `qb`: #3235. `h`: #3087. `k`: #3244. `l`, `i`: #3281. `nc`: Codex's open thread on #3417, and the LAB iRule (`pack.irul`).
- `scripts/`: `tests.sh` (build, suites, replays), `gate1.sh` (`rust-check` and `prep-pr`), `rc.sh`, `lint.sh`, `replay.py`, `corpus.py`, `codes_off.py` (O codes off at random, #3256). They hold absolute paths of the old container; set `S`, `W` and the tree paths first.
- `scripts/rebase_copy_alternative.py`: the larger fix for the Codex thread, not used (see the board).
- `results/r-<issue>-<set>.log`: rows that match, then the rows that do not. `corpus-<issue>.txt`: 916 files against `rust`. `suites-<issue>-summary.txt`: result lines. The #3240 and #3386 files may come from a run that was stopped; the board says which commit passed what.
- `pr-text/`: the bodies of #3417, #3428 and #3435.
