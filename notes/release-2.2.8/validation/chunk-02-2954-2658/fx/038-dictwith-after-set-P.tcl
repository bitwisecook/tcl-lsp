proc p {} {
puts [list [set x {k 1}] [dict with x {}]]
}
p
