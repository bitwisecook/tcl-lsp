proc p {} {
proc set {args} {return 7}
puts [list [set x 1] $x]
}
p
