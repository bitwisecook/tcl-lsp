proc p {} {
puts [list [set x 1] $x]
proc set {args} {return 7}
}
p
