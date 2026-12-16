proc p {name} {set n abc; return [incr $name]}
puts [p n]
