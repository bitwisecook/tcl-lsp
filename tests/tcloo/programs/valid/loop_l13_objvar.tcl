oo::class create C {variable n; method r {} {set n 0; set me [self]; while {$n < 3} {$me inc}; puts $n}; method inc {} {incr n}}
[C new] r
