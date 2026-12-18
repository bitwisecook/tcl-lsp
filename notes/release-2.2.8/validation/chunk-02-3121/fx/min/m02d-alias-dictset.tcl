proc p {} {
    upvar 0 target alias
    puts [list [dict set alias k v] $target]
}
p
