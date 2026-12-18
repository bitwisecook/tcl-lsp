proc q {} {
    upvar 0 target alias
    if {1} {
        puts [list [set alias 7] $target]
    }
}
q
