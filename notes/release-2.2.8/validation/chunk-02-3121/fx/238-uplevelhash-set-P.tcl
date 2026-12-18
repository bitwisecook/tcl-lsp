proc p {} {
puts [list [uplevel #0 {set x 1}] $x]
}
p
