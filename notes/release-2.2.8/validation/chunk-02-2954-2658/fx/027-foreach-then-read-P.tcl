proc p {} {
puts [list [foreach x {1 2} {}] $x]
}
p
