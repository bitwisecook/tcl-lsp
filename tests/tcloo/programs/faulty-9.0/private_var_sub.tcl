oo::class create A {private variable v; constructor {} {set v 1}}
oo::class create B {superclass A; variable v; method m {} {return $v}}
[B new] m
