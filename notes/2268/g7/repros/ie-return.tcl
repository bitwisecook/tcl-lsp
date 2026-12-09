proc p {k} { set a(x) 1; return [info exists a($k)] }
puts [p x]
