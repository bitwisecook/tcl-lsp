# #2616: Bytecode parity: compiled Tcl 9.1 switch -integer -nocase rejects a literal call
switch -integer -nocase -- 01 {1 {puts numeric} default {puts string}}
