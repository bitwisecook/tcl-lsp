oo::class create C {variable n; method r {} {set n 0; while {$n < 3} {my inc; set z 1}; puts $n}; method inc {} {incr n}}
[C new] r
