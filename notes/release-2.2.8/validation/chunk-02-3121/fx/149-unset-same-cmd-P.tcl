proc p {} {
puts [list [set x 1] [unset x] $x]
}
p
