oo::class create C {variable n; method r {} {set n 1; after 0 [list [self] s]; vwait [my varname n]; puts $n}; method s {} {set n 7}}
[C new] r
