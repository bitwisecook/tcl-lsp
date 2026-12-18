proc p {} {
set y 1
puts [list [set x 7] [unset y] $x]
}
p
