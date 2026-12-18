proc q {} {
    upvar 0 target alias
    puts [list [set alias 7] [string length x] $target]
}
q
