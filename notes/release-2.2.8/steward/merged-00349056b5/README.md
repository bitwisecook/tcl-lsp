# Steward's replay of pull requests 8 and 9 (#3737, #3748)

`rust` `00349056b5` against `rust` before pull request 8 (the head of pull request 7).

- **New build:** `9a805585fd`, compiled into an empty folder. `00349056b5` differs from it only in one test file.
- **Machine:** Ubuntu 26.04, tclsh 8.4 to 9.1.
- `rep.py NEW OLD`: the cases of each issue and forms of my own, with controls that must stay silent. Renames run the program in tclsh 8.6 before and after.
- `result.txt`: for each issue the number of cases, how many are right on the new and on the old build, and how many renames are refused.

A refused rename changes nothing. #3617 asks for "edit every place or be refused".

The larger sets ran on the same build: 1,128 rename programs without a wrong rename that isn't refused, no false W308, and 882 source files of Tcllib compared warning by warning. The sets are on `claude/steward-program-sets`.
