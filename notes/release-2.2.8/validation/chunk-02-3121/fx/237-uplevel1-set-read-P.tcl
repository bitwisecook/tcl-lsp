proc p {} {
proc q {} {uplevel 1 {set x 1}}
puts [list [q] $x]
}
p
