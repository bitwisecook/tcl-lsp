oo::class create A {constructor {x y} {}}
oo::class create B {superclass A; constructor {args} {next {*}$args 2}}
B new 1; puts ok
