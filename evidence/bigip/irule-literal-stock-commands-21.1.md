# Literal stock Tcl commands in a 21.1 iRule: load verdict and run-time presence

Measured on 28 November 2026 on the BIG-IP VE lab guest on `tank`, BIG-IP 21.1.0.1 build 0.0.26. Part of the answer to
F5-N01 ([question](questions/f5-name-handling-request.md)): which stock commands a rule may name literally, and which exist at
run time. The question file for the TMM literal-control half is
[f5-name-handling-request](questions/f5-name-handling-request.md).

## Method

For each command `C` the appliance ran, from a shell, with the rule name proved absent first and absent afterwards:

```sh
printf 'ltm rule /Common/bnc_rn01 {\nwhen RULE_INIT { if {0} { %s } }\n}\n' "$C" > r.conf
tmsh -q load sys config merge file r.conf verify
```

The command appears with no arguments inside `if {0}`, so it never runs; the loader still checks it. "argument check"
means the loader knew the command and refused the empty argument list (so the name is accepted); "disabled",
"undefined procedure" and "not valid in scope" refuse the name. Run-time presence is `llength [info commands ::C]` from
`RULE_INIT` with the name held in a variable ([evidence](../tcl/bigip-bq-n01-runtime-command-presence.md)).

## Result

| Command | Load verdict | Present at run time | Loader message |
|---|---|---|---|
| `after` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: ["invalid argument ; expected syntax spec: (MILLI_SECONDS\|cancel\|info) "][after ] |
| `append` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][append ] |
| `array` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][array ] |
| `binary` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][binary ] |
| `break` | accepted | 1 |  |
| `case` | argument check | 1 | There were warnings: /Common/bnc_rn01:1: warning: [deprecated usage, use "switch" instead][case ] 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: |
| `catch` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][catch ] |
| `cd` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "cd"][cd ] |
| `clock` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][clock ] |
| `close` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: ["unexpected end of arguments;expected argument spec:CONNECTION"][close ] |
| `concat` | accepted | 1 |  |
| `continue` | accepted | 1 |  |
| `dict` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: dict][dict ] |
| `encoding` | argument check | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][encoding ] |
| `eof` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "eof"][eof ] |
| `error` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][error ] |
| `eval` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][eval ] |
| `exec` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "exec"][exec ] |
| `exit` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "exit"][exit ] |
| `expr` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][expr ] |
| `fblocked` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "fblocked"][fblocked ] |
| `fconfigure` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "fconfigure"][fconfigure ] |
| `fcopy` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "fcopy"][fcopy ] |
| `file` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "file"][file ] |
| `fileevent` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][fileevent ] |
| `flush` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "flush"][flush ] |
| `for` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][for ] |
| `foreach` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][foreach ] |
| `format` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][format ] |
| `gets` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "gets"][gets ] |
| `glob` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "glob"][glob ] |
| `global` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][global ] |
| `history` | accepted | 0 |  |
| `if` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [missing an expression][ ] |
| `incr` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][incr ] |
| `info` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][info ] |
| `interp` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "interp"][interp ] |
| `join` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][join ] |
| `lappend` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lappend ] |
| `lassign` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: lassign][lassign ] |
| `lindex` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lindex ] |
| `linsert` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][linsert ] |
| `list` | accepted | 1 |  |
| `llength` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][llength ] |
| `load` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "load"][load ] |
| `lrange` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lrange ] |
| `lrepeat` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: lrepeat][lrepeat ] |
| `lreplace` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lreplace ] |
| `lsearch` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lsearch ] |
| `lset` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lset ] |
| `lsort` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][lsort ] |
| `namespace` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "namespace"][namespace ] |
| `open` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "open"][open ] |
| `package` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "package"][package ] |
| `pid` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "pid"][pid ] |
| `proc` | not valid in scope | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is not valid in the current scope][proc ] |
| `puts` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][puts ] |
| `pwd` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "pwd"][pwd ] |
| `read` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][read ] |
| `regexp` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][regexp ] |
| `regsub` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][regsub ] |
| `rename` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "rename"][rename ] |
| `return` | accepted | 1 |  |
| `scan` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][scan ] |
| `seek` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "seek"][seek ] |
| `set` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][set ] |
| `socket` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "socket"][socket ] |
| `source` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "source"][source ] |
| `split` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][split ] |
| `string` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][string ] |
| `subst` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][subst ] |
| `switch` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][switch ] |
| `tell` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "tell"][tell ] |
| `time` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "time"][time ] |
| `trace` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][trace ] |
| `unknown` | disabled | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "unknown"][unknown ] |
| `unset` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][unset ] |
| `update` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "update"][update ] |
| `uplevel` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][uplevel ] |
| `upvar` | accepted | 1 |  |
| `variable` | accepted | 1 |  |
| `vwait` | disabled | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [command is disabled: "vwait"][vwait ] |
| `while` | argument check | 1 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [wrong # args][while ] |
| `apply` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: apply][apply ] |
| `chan` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: chan][chan ] |
| `coroutine` | undefined procedure | 0 | 01070151:3: Rule [/Common/bnc_rn01] error: /Common/bnc_rn01:1: error: [undefined procedure: coroutine][coroutine ] |

Refused at load but present at run time (reachable only through a computed head): `eof`, `fblocked`, `fcopy`, `flush`, `gets`, `interp`, `namespace`, `package`, `pid`, `rename`, `seek`, `tell`, `time`, `update`, `vwait`.

Accepted by the loader but absent at run time: `encoding`, `history`.
