proc p {} {
proc w {} {set x 1}
puts [list [w] $x]
}
p
