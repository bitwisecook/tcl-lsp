oo::class create A {constructor {a} {puts hi}}
oo::class create B {superclass A}
B new
