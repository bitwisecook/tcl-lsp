proc p {} {
    upvar 0 target alias
    puts [list [set target] [set alias 7] $target]
}
p
