# Wrong renames that `rust` refuses

`third.py` runs 456 programs of three files. The repair of #3753 (9d06eeaca8) renames wrongly 186 times, always where v2.2.7 does too. `rust` 00349056 refuses 50 of them: these 25 places, each with a free and a taken new name. The steward accepted them for 2.2.8.

    ALL=1 J=2 python3 third.py SERVER 8.6 [regex]

It needs `renlib.py` of `release-2.2.8/woren`.

| Program | Name | Place |
|---|---|---|
| `loop-bothcls` | `sum` | a.tcl:1:28 |
| `loop-bothclass` | `K` | a.tcl:2:2 |
| `loop-bothclass` | `K` | b.tcl:3:2 |
| `loopfile-bothcls` | `sum` | a.tcl:1:28 |
| `loopfile-bothclass` | `K` | a.tcl:2:2 |
| `loopfile-bothclass` | `K` | b.tcl:3:2 |
| `glob-bothcls` | `sum` | a.tcl:1:28 |
| `glob-bothclass` | `K` | a.tcl:2:2 |
| `glob-bothclass` | `K` | b.tcl:3:2 |
| `proc-bothcls` | `sum` | a.tcl:1:28 |
| `proc-bothclass` | `K` | a.tcl:2:2 |
| `proc-bothclass` | `K` | b.tcl:3:2 |
| `eval-bothcls` | `sum` | a.tcl:1:28 |
| `eval-bothclass` | `K` | a.tcl:2:2 |
| `eval-bothclass` | `K` | b.tcl:3:2 |
| `child-bothcls` | `sum` | a.tcl:1:28 |
| `child-bothclass` | `K` | a.tcl:2:2 |
| `child-bothclass` | `K` | b.tcl:3:2 |
| `index-define` | `K` | a.tcl:2:18 |
| `index-bothcls` | `sum` | a.tcl:2:28 |
| `index-bothclass` | `K` | a.tcl:2:18 |
| `index-bothclass` | `K` | b.tcl:2:8 |
| `index1-bothcls` | `sum` | a.tcl:1:28 |
| `index1-bothclass` | `K` | a.tcl:2:2 |
| `index1-bothclass` | `K` | b.tcl:3:2 |
