oo::class create M {variable n; method r {} {set n 0; while {$n < 3} {next}; puts $n}}
oo::class create C {mixin M; variable n; method r {} {incr n}}
[C new] r
