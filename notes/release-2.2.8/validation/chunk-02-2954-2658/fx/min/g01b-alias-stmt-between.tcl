proc q {} {
    upvar 0 target alias
    set n 0
    puts [list [set alias 7] $target]
}
q
