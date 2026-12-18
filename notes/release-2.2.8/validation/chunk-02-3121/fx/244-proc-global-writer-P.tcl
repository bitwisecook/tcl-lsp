proc p {} {
proc w {} {global x; set x 1}
puts [list [w] $x]
}
p
