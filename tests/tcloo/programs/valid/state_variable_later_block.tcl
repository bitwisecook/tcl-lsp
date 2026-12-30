oo::class create C {method r {} {set n 0; while {$n < 3} {my inc}; puts $n}; method inc {} {incr n}}
oo::define C variable n
[C new] r
