oo::class create A {method m {x} {}}
oo::class create B {superclass A; method m {x} {next}}
[B new] m 1
