oo::class create C {variable done; method r {} {set done 0; while {!$done} {my step}; puts end}; method step {} {set done 1}}
[C new] r
