proc p {} {
proc lassign {args} {return 0}
puts [list [lassign {1 2} p x] $x]
}
p
