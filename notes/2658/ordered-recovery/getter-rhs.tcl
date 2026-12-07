proc p {} {
    upvar 0 target alias
    puts [list [set alias [set target]] $target]
}
p
