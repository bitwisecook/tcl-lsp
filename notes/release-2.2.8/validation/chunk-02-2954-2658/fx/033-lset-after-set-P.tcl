proc p {} {
puts [list [set x {b}] [lset x 0 a]]
}
p
