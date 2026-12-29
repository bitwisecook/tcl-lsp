oo::class create C {variable n; filter f; method f args {incr n; next {*}$args}; method r {} {set n 0; while {$n < 3} {my x}; puts $n}; method x {} {}}
[C new] r
