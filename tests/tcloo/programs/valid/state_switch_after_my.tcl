oo::class create C {variable d; method r {} {set d a; my step; switch $d {a {puts a} b {puts b}}}; method step {} {set d b}}
[C new] r
