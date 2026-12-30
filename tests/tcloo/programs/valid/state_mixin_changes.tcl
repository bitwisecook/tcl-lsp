oo::class create M {variable n; method inc {} {incr n}}
oo::class create C {mixin M; variable n; method r {} {set n 0; while {$n < 3} {my inc}; puts $n}}
[C new] r
