proc p {} {
puts [list [apply {{} {set x 1}}] $x]
}
p
