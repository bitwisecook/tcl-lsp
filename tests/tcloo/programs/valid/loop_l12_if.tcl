oo::class create C {variable n; method r {} {set n 0; my inc; if {$n == 0} {puts zero} else {puts $n}}; method inc {} {incr n}}
[C new] r
