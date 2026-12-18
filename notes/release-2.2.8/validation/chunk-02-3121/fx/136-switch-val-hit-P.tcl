proc p {} {
puts [list [switch a {a {set x 1}}] $x]
}
p
