proc q {} {
    upvar 0 target alias
    set r [list [set alias 7] $target]
}
q
