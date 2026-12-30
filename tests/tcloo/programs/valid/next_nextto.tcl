oo::class create A {constructor {a} {puts A$a}; method m {x} {return A$x}}
oo::class create B {superclass A; constructor {a b} {next $a; puts B$b}; method m {x} {return B[next $x]}}
oo::class create D {superclass B; constructor {} {nextto A 1}; method m {x y} {return D[nextto A $x]$y}}
puts [[B new 1 2] m 3]; puts [[D new] m 3 4]
