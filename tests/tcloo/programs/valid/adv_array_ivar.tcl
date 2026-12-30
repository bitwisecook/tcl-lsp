oo::class create C {variable a; method r {} {set a(x) 1; my w; puts $a(x)}; method w {} {array set a {x 5}}}
[C new] r
