proc p {} {
    upvar 0 t a1
    upvar 0 a1 a2
    puts [list [set a2 7] $t]
}
p
