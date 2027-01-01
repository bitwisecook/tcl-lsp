proc init {} {oo::class create ::K {variable v; constructor {} {set v 1}; method g {} {return $v}}}
init; puts [[K new] g]
