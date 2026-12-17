proc p {} {
puts [list [expr {[set x 1] + 1}] $x]
}
p
