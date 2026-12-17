proc p {} {
upvar 0 t a
puts [list [set a 7] $t $u]
}
p
