proc p {} {
puts [list [array set x {k 1}] $x(k)]
}
p
