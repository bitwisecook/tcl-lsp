oo::class create C {variable n; constructor {} {set n 0}; method r {} {while {$n < 3} {my inc}; puts $n}; method inc {} {incr n}}
[C new] r
