# Repairs of #3709 and #3713 for PR 12, 4cb0992140

Server built from exactly 4cb09921402a2eb1f6ff6964ef9f965bde88f430 (on `rust` 63039a618b), Rust 1.101.0, tclsh 8.6, 9.0 and 9.1.

- `pr12.py`, 196 programs: 126 loops, 50 "Inline proc" bodies, 20 of `loops.py`. Results `f86`, `f90`; the same on 63039a618b: `pr12-r10`.
  Left: `lsort -command k` (nx_22). nx_16 prints times of `time`. "Invert comparison" is meant.
- `issues.py`, the 162 programs of #3702 to #3715 and #3735: `r1386`, `r1390`. Left: `{$z}` in an expression (i3707_05).
- `left.py`: the four forms of #3772.
