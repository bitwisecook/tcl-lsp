oo::class create C {variable n; destructor {set n 0; while {$n < 3} {my inc}; puts $n}; method inc {} {incr n}}
[C new] destroy
