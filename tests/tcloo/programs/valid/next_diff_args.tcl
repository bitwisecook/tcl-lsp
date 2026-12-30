oo::class create A {method m {} {return A}}
oo::class create B {superclass A; method m {x} {next}}
puts [[B new] m 1]
