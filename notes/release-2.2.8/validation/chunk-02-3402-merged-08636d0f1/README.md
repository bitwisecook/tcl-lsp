# #3402 on merged `rust` `08636d0f1` (#3358, #3390)

Clean `ci` build. `issue.py TCL` checks the tables of both issues and three controls: `issue.txt`, 0 wrong. `m.py 800` with `an.py` runs 800 generated two-event iRules: `generated-800.txt`. The rows left (`dyn`, `alias`, `vars`, `upv`, `names`, `size`) are #3397; `afterid` is the unused `id` of the program itself.

`subst-3391.py 9.0 7 0` is the Tcl 9.0 sample for review thread 5044221040 on #3391: 386 programs, 30 wrong before, 25 now, none worse, none with a flag.
