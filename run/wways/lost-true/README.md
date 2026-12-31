# True W308 of v2.2.7 that pull request 8 no longer gives

Seven random programs, 12 warnings, on 8's repair 304d8eae. These calls do fail in tclsh, so each is a true warning that was lost. The steward accepted the loss on 2026-12-31 (relayed by the coordinator). The reasons are the reading of the thread that ran the checks; nobody else has checked them.

| program | lines | why the warning went |
|---|---|---|
| `w.0038` (Tcl 8.6) | 116 | `mk1` runs `time {if ... {return [D new]}}`, so the call can return a D, which has the method. (reduced) |
| `v.0051` (Tcl 8.6) | 37, 38 | `mk0` runs a script that the caller gives (`time $s`), so the call can return any class. (reduced) |
| `v.0058` (Tcl 8.6) | 46, 48 | `mk1` runs a script that the caller gives (`namespace eval :: $s`), so the call can return any class. (reduced) |
| `w.0004` (Tcl 8.6) | 83, 84, 85 | class A replaces its own `new`, so `A new` gives a B: the old warning named the wrong class. (reduced) |
| `w.0044` (Tcl 9.0) | 83 | class D has `self forward new B new`, so `D spawn` gives a B. (read, not reduced) |
| `w.0066` (Tcl 9.0) | 134 | class A has `self forward new B new`, so `A spawn` gives a B. (read, not reduced) |
| `w.0069` (Tcl 9.0) | 28, 29 | class A has `self forward new B new`, so `A spawn` gives a B. (read, not reduced) |
