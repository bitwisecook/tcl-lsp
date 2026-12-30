oo::class create A {variable n; method r {} {incr n}}
oo::class create C {superclass A; variable n; method r {} {set n 0; while {$n < 3} {nextto A}; puts $n}}
[C new] r
