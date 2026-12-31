# Replay of #3539, #3606 and #3630 after PRs #3737 and #3748 merged

`rust` `00349056b5b05c49045dad7402ee46b6e954b782`, built from a clean checkout into an empty target directory (`tcl 0.1.0+g00349056`).

| Issue | Cases | Right now | Verdict |
|---|---|---|---|
| #3539 renames that break the program | 12 + 48 + 5 | 65 of 65 | can be closed |
| #3606 variable as the command word | 8 | 8 of 8 | stays closed |
| #3630 names given to `unset` | 16 + 1 | 17 of 17 | stays closed |

- [`replay6.py`](../merged-f3239f129f/replay6.py) holds the programs of the three issues. It gave 47 of 50 after #3727, where the method program of #3539 was wrong; now 50 of 50 (`replay6.txt`).
- `replay8.py BINDIR PROBE` adds 49 cases. 44 have a method call in a word that goes on after the bracket or starts another one: `[my draw]2`, `[my draw]-[my draw]`, `[my draw [my draw]2]3`, `[list [my draw]2]`, inside `expr`, `set` and `if`, each inside a method and through `$w`. Each is renamed from the definition, from `my draw` and from `$w draw`, and its references are read. Four have the class in a sourced file or a method that is inherited, and one renames a variable for #3630. 49 of 49 are right (`replay8.txt`); the build of `f3239f129f` gets 16 (`before8.txt`).
- [`replay.py`](../merged-e7bc2978d0/replay.py), with the ensemble forms from the comment on #3539: 46 of 46 (`replay.txt`).

A rename is applied, and the program has to print the same under tclsh 8.6 and 9.0. A rename that is refused with a reason also counts as right. That happens once for #3539: `namespace export h*` doesn't match the new name.
