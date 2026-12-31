oo::class create C {variable done; method r {} {set done 0; after 1 [namespace code {my step}]; while {!$done} {update}; puts end}; method step {} {set done 1}}
[C new] r
