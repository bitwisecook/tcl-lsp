oo::class create C {variable d; method r {} {set d 0; my step; if {$d} {puts done} else {puts not}}; method step {} {set d 1}}
[C new] r
