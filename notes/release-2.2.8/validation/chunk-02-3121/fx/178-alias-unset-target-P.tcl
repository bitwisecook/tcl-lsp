proc p {} {
upvar 0 t a
puts [list [set a 7] [unset t] $t]
}
p
