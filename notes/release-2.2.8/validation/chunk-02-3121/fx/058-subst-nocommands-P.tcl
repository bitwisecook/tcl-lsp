proc p {} {
puts [list [subst -nocommands {[set x 1]}] $x]
}
p
