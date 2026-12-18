proc p {} {
puts [list [lset x 0 a] [set x {b}]]
}
p
