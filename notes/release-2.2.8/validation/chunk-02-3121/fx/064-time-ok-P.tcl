proc p {} {
puts [list [time {set x 1}] $x]
}
p
