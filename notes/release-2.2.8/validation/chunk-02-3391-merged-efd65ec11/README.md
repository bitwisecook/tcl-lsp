# #3391 replayed on merged `rust` `efd65ec117`

Clean `ci` build. `before` is the build of `claude/2.2.8-02-3453`, on `rust` `08636d0f1`, without #3391.

- `iss.py`: the forms in #3295 on Tcl 8.4 to 9.1. 50 cases, 0 wrong.
- `ixs.py`: 260 random programs of the #3295 matrix per release. Wrong before and after: 90 and 5 on 8.4, 67 and 2 on 8.6.
- `ixn-9.0.txt`: all 1,974 programs on 9.0 before the merge, 550 and 6.

What is left: a variable read only in a `return` value (#3337), and a computed name read inside an expression (#3381).
