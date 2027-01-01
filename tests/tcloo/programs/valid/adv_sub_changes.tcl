oo::class create A {variable n; constructor {} {set n 1; my init; puts $n}; method init {} {}}
oo::class create B {superclass A; variable n; method init {} {set n 9}}
B new
