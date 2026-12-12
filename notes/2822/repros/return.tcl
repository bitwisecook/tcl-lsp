proc p {k} {set a(x) 1; return [incr a($k)]}
puts [p x]
