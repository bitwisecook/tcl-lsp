oo::class create C {variable opts; constructor args {set opts [dict merge {-x 1} $args]}; method o {k} {dict get $opts $k}}
puts [[C new -x 4] o -x]
