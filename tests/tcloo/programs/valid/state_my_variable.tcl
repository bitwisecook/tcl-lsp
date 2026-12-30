oo::class create C {method r {} {my variable n; set n 0; while {$n < 3} {my inc}; puts $n}; method inc {} {my variable n; incr n}}
[C new] r
