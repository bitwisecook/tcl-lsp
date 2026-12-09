proc p {k} { set a(x) 1; return [info exists a(x)] }
puts [p x]
