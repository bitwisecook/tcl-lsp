# Replay of merged `rust` 63039a618b (#3753) by the steward

Clean release build of exactly that commit on Linux, next to v2.2.7.

## `edits/`: the editor's quick fixes and refactorings (#3702 to #3715, #3735)

`qf.py` asks the language server for every edit at every word, bracket, line and pair of lines of the 37 programs in `qf.txt`: the examples of the issues and near forms of them. It applies each edit and runs the program before and after on tclsh 8.6 and 9.0.

| | Edits | Edits that change the output |
|---|---|---|
| 63039a618b | 1,294 | 26 |
| v2.2.7 | 1,200 | 185 |

The 26 are listed in `result.txt`, each once for 8.6 and once for 9.0:

- **Meant so (12 of the 26):** the quote fix changes the quotes that are printed or counted (6 programs with their edit, twice).
- **The program failed or didn't end before the edit (6):** `foreach i {1 2} "puts \$i$x"`, `while $y {…}` and `regexp $s` with `-x` in `s`. The edit repairs them.
- **A variable that holds a list (4):** `eval "cmd lit $x"` with two words in `x`. The fix gives the command one argument, and says so in its title. #3702 and #3703 accept this for a command with a literal name.
- **Wrong (4):** "Inline proc" with `[g]$x` in the body (#3713 stays open for it), and "Extract selection into proc" with `$x eq {$q}` (goes into an issue for after 2.2.8).

`inline-namespace.txt` has 19 forms of a call in the body; 4 are wrong (`[g]x`, `"<[g]>"` in an `if`, `"[g]a"` in `expr`, `[g]b` in `catch`). `extract-loop.txt` has 8 loops; 5 are wrong (a value from the round before). #3709 and #3713 stay open until that is repaired. v2.2.7 has both faults too.

## `issues/`: the other issues

`pr10.py` and `pr11.py` hold the programs of each issue with near forms; `result.txt` is the output, with the build before the merge (`j9`, 00349056b5) beside it. `run.sh` also has the `clock` programs of #3738 and the three lines of #3756.

- **#3734, #3729, #3736, #3741:** every case right (9, 22, 7 and 6).
- **#3692:** 15 renames, 4 right and 11 refused, none breaks its program. Before the merge 10 of them did.
- **#3738:** `clock format`, `scan` and `add` print what tclsh 8.5, 8.6, 9.0 and 9.1 print, each with the library of its release. The row "clock 8.6 DIFF" comes from an 8.6.19 library, which demands exactly 8.6.19 of any Tcl.
- **#3756:** completion after each of the three lines answers in 0.01 s.
- **#3617, #3619:** the renames are right or refused. The rows listed as not right are those that #3752 and #3745 keep open.
- **#3618:** `tcloo-editor.py` asks for signature help, hover, completion and definition at 21 places of a file with two classes and of a second file that sources it. 63039a618b answers all 21, 00349056b5 answers 20 and v2.2.7 answers 6.
