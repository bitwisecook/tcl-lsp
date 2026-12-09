proc p {k} { set a(x) 1; puts [info exists a($k)] }
puts [p x]
