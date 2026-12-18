proc p {} {
puts [list [regsub a a b x] $x]
}
p
