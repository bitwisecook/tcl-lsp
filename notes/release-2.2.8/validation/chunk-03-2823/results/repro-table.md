| repro | what | tclsh 8.4 / 8.5 / 8.6 / 9.0 / 9.1 | CLI base (8.6) 1-based | CLI fixed (8.6) 1-based | CLI fixed (9.0) | LSP base 8.6 (0-based) | LSP fixed 8.6 | LSP fixed 9.0 |
|---|---|---|---|---|---|---|---|---|
| new1-foreach-empty-write | no T100 expected: the loop body never runs, tclsh prints clean | clean / clean / clean / clean / clean | - | T100@5:10 | T100@5:10 | - | T100@4:9 | T100@4:9 |
| new2-quoted-eval-data-only | tainted value is only the argument of puts inside a quoted eval word; tclsh prints hello, runs nothing from the input | hello / hello / hello / hello / hello | - | T100@5:10 | T100@5:10 | - | T100@4:9 | T100@4:9 |
| new3-global-in-namespace-eval-9x | Tcl 8.4-8.6 link ::x here (prints MARK); 9.0/9.1 do not (prints clean) | MARK / MARK / MARK / clean / clean | - | T100@5:10 | T100@5:10 | - | T100@4:9 | T100@4:9 |
| exp1-array-whole-alias | alias of a whole array | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp1b-array-element-alias | alias of one array element | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp2-qualified-twin-root | nq::x and ::nq::x at the root frame | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp2b-triple-colon | :::x spelling of ::x | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp4-return-value | taint through an alias then out through return | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp4b-call-argument | taint through an alias then into a callee argument | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp5-upvar-expansion | upvar with {*} argument expansion (8.5+) | ERR: extra characters after close-b / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp6-uplevel-global-write | write through an uplevel #0 script, read by the ::x spelling | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| known1-clean-overwrite-3095 | #3095: clean overwrite through the other spelling still warns (tclsh prints clean) | clean / clean / clean / clean / clean | T100@5:10 | T100@5:10 | T100@5:10 | T100@4:9 | T100@4:9 | T100@4:9 |
| older1-regexp-output | no alias at all: regexp output variable is not tainted | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| older2-argv-colon | no alias: $::argv is not a source | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| older3-cross-proc-upvar1 | cross-proc write through upvar 1 | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| ctl1-upvar0-tp | the issue repro: T100 expected | MARK / MARK / MARK / MARK / MARK | - | T100@5:10 | T100@5:10 | - | T100@4:9 | T100@4:9 |
| older4-variable-cross-frame-read | write in the namespace-eval frame, read at the root frame by absolute name (different frames) | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| exp2c-upvar-qualified-root-relative-read | alias to ::nq::x at the root frame, read by the relative spelling nq::x | MARK / MARK / MARK / MARK / MARK | - | - | - | - | - | - |
| new1b-constant-variable-condition | write in a branch whose condition is a variable holding a constant; tclsh prints clean (older alias-free FP: d3 below) | clean / clean / clean / clean / clean | - | T100@6:10 | T100@6:10 | - | T100@5:9 | T100@5:9 |
| new1c-for-never-true | write in a for loop whose condition is false on entry; tclsh prints clean | clean / clean / clean / clean / clean | - | T100@5:10 | T100@5:10 | - | T100@4:9 | T100@4:9 |
| older5-const-condition-alias-free | no alias: the same dead-branch write already warns on base (older imprecision that new1b exposes through an alias) | clean / clean / clean / clean / clean | T100@5:10 | T100@5:10 | T100@5:10 | T100@4:9 | T100@4:9 | T100@4:9 |
