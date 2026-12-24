proc p {x} {set n 41; puts [plus n]; puts $n}
rename incr plus

p 0
p 1
