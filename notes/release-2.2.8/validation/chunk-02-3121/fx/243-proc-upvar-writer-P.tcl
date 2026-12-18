proc p {} {
proc w {} {upvar 1 x x; set x 1}
puts [list [w] $x]
}
p
