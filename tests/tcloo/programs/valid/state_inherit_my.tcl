oo::class create A {variable n; method inc {} {incr n}}
oo::class create C {superclass A; variable n; method r {} {set n 0; while {$n < 3} {my inc}; puts $n}}
[C new] r
