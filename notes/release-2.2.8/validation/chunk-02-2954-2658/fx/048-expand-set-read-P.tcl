proc p {} {
puts [list {*}[list [set x 1]] $x]
}
p
