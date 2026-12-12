proc p {k} {set a(x) 1; if {[incr a($k)] == 2} {puts yes}}
p x
