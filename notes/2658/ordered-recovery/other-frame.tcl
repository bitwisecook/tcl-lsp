proc p {} {
    upvar 1 target alias
    puts [list [set alias 7] $target]
}
proc caller {} {
    set target 0
    p
}
caller
