proc p {k} { set a(x) 1; puts [set a($k)] }
puts [p x]
