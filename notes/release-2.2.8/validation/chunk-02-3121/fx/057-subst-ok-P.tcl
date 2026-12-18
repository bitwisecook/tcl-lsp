proc p {} {
puts [list [subst {[set x 1]}] $x]
}
p
