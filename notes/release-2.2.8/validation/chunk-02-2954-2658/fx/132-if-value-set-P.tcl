proc p {} {
puts [list [if 1 {set x 1}] $x]
}
p
