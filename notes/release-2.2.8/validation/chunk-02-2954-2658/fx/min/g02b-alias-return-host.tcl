proc q {} {
    upvar 0 target alias
    return [list [set alias 7] $target]
}
q
