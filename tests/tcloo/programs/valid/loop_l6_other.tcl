oo::class create C {variable n; method r {o} {set n 0; while {$n < 3} {$o tick [self]}; puts $n}; method inc {} {incr n}}
oo::class create T {method tick {o} {$o inc}}
[C new] r [T new]
