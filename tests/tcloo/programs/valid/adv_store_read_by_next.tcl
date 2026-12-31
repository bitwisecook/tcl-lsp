oo::class create A {variable n; method a {} {puts $n}}
oo::class create B {superclass A; variable n; method a {} {set n 1; next; set n 2; next}}
[B new] a
