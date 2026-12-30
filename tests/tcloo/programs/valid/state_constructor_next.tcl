oo::class create A {variable n; constructor {} {incr n}}
oo::class create C {superclass A; variable n; constructor {} {set n 0; next; if {$n} {puts changed} else {puts same}}}
C new
