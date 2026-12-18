proc p {} {
puts [list [set x 7] [unset -nocomplain x] $x]
}
p
