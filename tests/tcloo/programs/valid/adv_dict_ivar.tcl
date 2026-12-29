oo::class create C {variable d; constructor {} {set d {a 1}}; method r {} {dict for {k v} $d {my drop $k}; return [dict size $d]}; method drop {k} {dict unset d $k}}
puts [[C new] r]
