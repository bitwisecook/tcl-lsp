proc p {name} {set a(k) 1; return [incr $name 2]}
puts [p a]
