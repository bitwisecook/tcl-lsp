oo::class create C {variable n; method r {} {set n 0; while {$n < 3} {set q [my inc]}; puts $n}; method inc {} {incr n}}
[C new] r
