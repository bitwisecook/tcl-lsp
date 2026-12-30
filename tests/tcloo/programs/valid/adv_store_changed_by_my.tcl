oo::class create C {variable n; method a {} {set n 1; my bump; puts $n; if {$n == 1} {puts same}}; method bump {} {incr n}}
[C new] a
