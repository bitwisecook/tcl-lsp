proc p {} {
set x 1
puts [list [set x 2] [unset x] [set x 3] $x]
}
p
