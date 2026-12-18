proc p {} {
    upvar 0 target alias
    puts [list [eval {set alias 7}] $target]
}
p
