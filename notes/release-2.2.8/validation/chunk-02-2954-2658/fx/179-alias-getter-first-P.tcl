proc p {} {
upvar 0 t a
puts [list [info exists a] [set a 7] $t]
}
p
