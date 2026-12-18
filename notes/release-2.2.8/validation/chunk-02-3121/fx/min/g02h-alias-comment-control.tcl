proc q {} {
    upvar 0 target alias
    # comment
    puts [list [set alias 7] $target]
}
q
