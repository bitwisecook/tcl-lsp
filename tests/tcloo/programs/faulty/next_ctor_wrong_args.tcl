oo::class create A {constructor {x} {}}
oo::class create B {superclass A; constructor {} {next}}
B new
