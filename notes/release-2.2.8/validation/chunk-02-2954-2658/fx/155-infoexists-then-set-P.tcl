proc p {} {
puts [list [info exists x] [set x 1] $x]
}
p
