oo::class create C {variable n; method f args {incr n; next {*}$args}; filter f; method q {} {}; constructor {} {set n 0}; method r {} {set n 1; my q; puts $n}}
[C new] r
