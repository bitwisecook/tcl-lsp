oo::class create C {variable n; method unknown {m args} {incr n}; method r {} {set n 1; my zork; puts $n}}
[C new] r
