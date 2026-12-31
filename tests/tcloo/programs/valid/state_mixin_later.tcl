oo::class create M {variable n; method inc {} {incr n}}
oo::class create C {variable n; method r {} {set n 0; while {$n < 3} {my inc}; puts $n}}
oo::define C mixin M
[C new] r
