proc p {} {
puts [list [try {set x 1}] $x]
}
p
