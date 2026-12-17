proc p {} {
puts [list {*}$x [set x {}]]
}
p
