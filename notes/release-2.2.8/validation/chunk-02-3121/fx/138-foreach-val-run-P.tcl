proc p {} {
puts [list [foreach i {1 2} {set x $i}] $x]
}
p
