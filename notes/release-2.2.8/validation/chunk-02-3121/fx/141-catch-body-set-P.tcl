proc p {} {
puts [list [catch {set x 1}] $x]
}
p
