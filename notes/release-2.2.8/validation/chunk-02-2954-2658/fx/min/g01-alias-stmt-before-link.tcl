proc q {} {
    set n 0
    upvar 0 target alias
    puts [list [set alias 7] $target]
}
q
