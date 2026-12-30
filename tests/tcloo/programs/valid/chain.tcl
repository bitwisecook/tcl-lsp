oo::class create S {variable l; constructor {} {set l {}}; method p {x} {lappend l $x; return [self]}; method g {} {return $l}}
puts [[[[S new] p 1] p 2] g]
