oo::class create C {variable n; forward bump my inc; method r {} {set n 0; while {$n < 3} {my bump}; puts $n}; method inc {} {incr n}}
[C new] r
