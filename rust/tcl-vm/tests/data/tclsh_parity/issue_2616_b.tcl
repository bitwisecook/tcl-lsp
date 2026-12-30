# #2616: Bytecode parity: compiled Tcl 9.1 switch -integer -nocase rejects a literal call
proc computed {} {set cmd switch; $cmd -integer -nocase -- 01 {1 {return numeric} default {return string}}}
puts [list [catch computed msg] $msg]
