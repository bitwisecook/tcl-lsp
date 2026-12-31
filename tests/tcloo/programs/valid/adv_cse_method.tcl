oo::class create C {variable n; constructor {} {set n 0}; method nxt {} {incr n}; method r {} {puts [my nxt][my nxt]; puts [expr {[my nxt] + [my nxt]}]}}
[C new] r
