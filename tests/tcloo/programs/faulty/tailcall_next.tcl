oo::class create A {method m {x} {return $x}}
oo::class create B {superclass A; method m {x} {tailcall next $x}}
puts [[B new] m 1]
