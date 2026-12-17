proc p {} {
    upvar 0 target a1
    upvar 0 target a2
    puts [list [set a1 7] $a2]
}
p
