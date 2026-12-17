proc p {} {
puts [list [interp eval {} {set x 1}] $x]
}
p
