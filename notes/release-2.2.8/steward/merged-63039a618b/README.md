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
