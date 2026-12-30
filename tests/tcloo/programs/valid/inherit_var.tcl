oo::class create A {variable v; constructor {} {set v 1}}
oo::class create B {superclass A; variable v; method g {} {return $v}}
puts [[B new] g]
