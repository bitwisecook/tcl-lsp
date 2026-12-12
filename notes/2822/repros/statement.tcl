proc p {k} { set a(x) 1; incr a($k); puts $a(x) }
p x
