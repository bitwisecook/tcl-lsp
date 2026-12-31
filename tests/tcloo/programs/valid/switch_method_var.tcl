oo::class create C {variable s; constructor {} {set s idle}; method go {e} {switch -- $s:$e {idle:start {set s run} run:stop {set s idle}}; return $s}}
puts [[C new] go start]
