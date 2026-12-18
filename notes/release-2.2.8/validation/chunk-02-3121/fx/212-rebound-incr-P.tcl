proc p {} {
proc incr {args} {return 0}
puts [list [incr x] $x]
}
p
