oo::class create C {variable n; method r {} {for {set n 0} {$n < 3} {} {my inc}; puts $n}; method inc {} {incr n}}
[C new] r
