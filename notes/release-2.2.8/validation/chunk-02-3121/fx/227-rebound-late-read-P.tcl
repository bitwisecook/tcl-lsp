proc p {} {
proc set {args} {return 7}
puts [list $x [set x 1]]
}
p
