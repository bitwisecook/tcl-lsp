proc p {} {
set x 1
puts [list [unset x] $x]
}
p
