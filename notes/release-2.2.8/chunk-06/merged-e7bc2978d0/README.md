# Replay of chunk 06's issues after PR #3643 merged with #3693

`rust` `e7bc2978d023a3d6ba9f34c1ac065c0fc5fd8ffc`, built from a clean checkout into an empty target directory (`tcl 0.1.0+ge7bc2978`).

- `replay.py BINDIR PROBE` runs 46 cases for #3540, #3412, #3204, #3196, #3202, #3582, #3591 and the repaired forms of #3539. A rename is applied, and the program has to print the same under tclsh 8.6 and 9.0. A class of #3202 has to be a symbol exactly where tclsh 9.0 creates it. `f5-query` has to print the same with and without the lone quotation mark.
- `replay.txt` is the merged build: 46 of 46 right.
- `before.txt` is `9587b250c2`, `rust` just before the merge: 6 of 46 right (one control of #3412, five of #3202). Every issue fails there.
- `sweep3204.py BINDIR [VERSION ...]` renames a procedure onto every command that tclsh refuses as a target, one program each. `sweep3204.txt` is the merged build: none of the 85, 165, 186, 215 and 245 commands that the registry names for Tcl 8.4, 8.5, 8.6, 9.0 and 9.1 loses the source.

Limit of #3204: a stock command that the registry does not name still counts as a free name. That is `::tcl::string::cat`, which the issue lists, and other parts of the built-in ensembles such as `::tcl::chan::blocked`. The report is the hint W123 with W128. A `rename` onto a name of a built-in ensemble's namespace also counts as possibly free after an earlier word names that ensemble (`rename x dict`, then `rename y ::tcl::dict::merge`), because that word may have removed it.

Still open: #3196 form L4 and the five programs in the table of #3539. Both are repaired in pull request 6.
