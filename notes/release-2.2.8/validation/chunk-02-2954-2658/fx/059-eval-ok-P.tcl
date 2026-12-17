proc p {} {
puts [list [eval {set x 1}] $x]
}
p
