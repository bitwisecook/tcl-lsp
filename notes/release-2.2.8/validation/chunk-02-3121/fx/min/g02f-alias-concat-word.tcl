proc q {} {
    upvar 0 target alias
    puts [set alias 7]$target
}
q
