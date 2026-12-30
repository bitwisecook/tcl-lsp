oo::class create C {variable n; method r {} {set n 1; my eval {set n 3}; puts $n}}
[C new] r
