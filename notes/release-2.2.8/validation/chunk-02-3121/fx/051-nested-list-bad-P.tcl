proc p {} {
puts [list [list $x] [list [set x 1]]]
}
p
