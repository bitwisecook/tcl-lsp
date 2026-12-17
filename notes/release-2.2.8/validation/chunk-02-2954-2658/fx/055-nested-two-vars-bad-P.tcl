proc p {} {
puts [list $y [set x [set y 1]]]
}
p
