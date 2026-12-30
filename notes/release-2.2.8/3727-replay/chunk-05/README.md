# Replay of #3727 on merged `rust` f3239f129f, chunk 05

2026-12-30. `tcl` was built from a clean checkout of the merge (`ci` profile). Its tree is the one of the last head, c247a9aa0c. Compared with v2.2.7 (`227`) and the W210 pull request #3661 at 5a72e7c3d3 (`5a7`). Reference: tclsh 8.6.18.

| Issue | Programs | Result | Verdict |
|---|---|---|---|
| #3551 | 18 from the issue, 1,332 generated with #3607 | all 18 right (v2.2.7: 8). Generated: 186 right W140, none that v2.2.7 gave is lost | fixed |
| #3607 | 3 from the issue, the same 1,332 | all 3 right. No false W140 on an eval that runs without an error (v2.2.7: 4) | fixed, with the two limits its text names |
| #3724 | 5 forms, 608 generated | the two forms marked for #3727 are right. `if {[catch $script err]}` and `catch $script` as a statement still give a false W210, as in v2.2.7 | stays open |
| endless `tcl diag` and `tcl opt` | 6 programs, 10 runs of each command | 120 of 120 end | fixed |

## Left

- W140 is missing in 80 of the 266 generated programs whose eval fails: inside a `while` or `for` whose condition reads a variable, and where `if 0 {drop}` follows the deletion. v2.2.7 is silent in all 80 too. #3608 holds other silent forms.
- W140 on an eval that never runs, because an earlier line of the program fails or its branch is dead: 276 programs, 146 in v2.2.7. They are neither right nor wrong here, because the eval has no result.
- `set rc [catch {eval $s} m]` followed on every path by `unset -nocomplain total` and `puts $total` always fails. v2.2.7 gives W210, and it has been missing since #3661 (23 of the 608 programs, in `w210-unseen-scripts.txt` under `A`, `LOST`, names `cae.*`). `eval $s` alone in its place is silent in v2.2.7 too. #3727 does not change this.

## Files

- `issue-examples.py`, `.txt`: the examples of the three issues, each with the builds side by side.
- `w140.py`, `.txt`: the generated W140 programs. An eval counts as failing if the child does not exist when tclsh runs it.
- `w210-unseen-scripts.py`, `.txt`: a script known only at run time before a read. `A` always fails in tclsh, `S` runs when the script sets the variable.
- `hang.py`, `.txt`: runs over 5 s, per program.
- `definition-words.py`, `nested-index-time.py`: the checks of the two review findings, run on the head before the merge (960 programs, no difference; 20,000 nested indexes take the server 2.5 s, 25 s before the repair).

The scripts expect the builds as `/tmp/steward/bin/tcl-NAME`.
