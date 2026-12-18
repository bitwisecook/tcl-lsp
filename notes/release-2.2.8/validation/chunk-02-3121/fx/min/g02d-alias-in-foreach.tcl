proc q {} {
    upvar 0 target alias
    foreach i {1} {
        puts [list [set alias 7] $target]
    }
}
q
