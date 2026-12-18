proc p {} {
puts [list [while 0 {set x 1}] $x]
}
p
