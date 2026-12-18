proc q {} {
    upvar 0 target alias
    upvar 0 other o2
    puts [list [set alias 7] $target]
}
q
