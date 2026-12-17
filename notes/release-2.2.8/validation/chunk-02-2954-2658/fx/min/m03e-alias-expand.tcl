proc p {} {
    upvar 0 target alias
    puts [list {*}[list [set alias 7]] $target]
}
p
