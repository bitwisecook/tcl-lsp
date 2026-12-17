proc p {} {
proc array {args} {return 0}
puts [list [array set x {k 1}] $x(k)]
}
p
