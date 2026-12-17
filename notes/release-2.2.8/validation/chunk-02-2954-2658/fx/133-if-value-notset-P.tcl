proc p {} {
puts [list [if 0 {set x 1} else {set y 2}] $x]
}
p
