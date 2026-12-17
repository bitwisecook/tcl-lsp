proc p {} {
puts [list [foreach i {} {set x 1}] $x]
}
p
