proc p {k} { set a(x) 1; return [set a($k)] }
puts [p x]
