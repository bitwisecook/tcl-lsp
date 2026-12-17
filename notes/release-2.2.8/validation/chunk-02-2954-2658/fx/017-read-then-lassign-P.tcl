proc p {} {
puts [list $x [lassign {1 2} p x]]
}
p
