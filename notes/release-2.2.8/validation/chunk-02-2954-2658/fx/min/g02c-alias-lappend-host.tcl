proc q {} {
    upvar 0 target alias
    lappend res [list [set alias 7] $target]
}
q
