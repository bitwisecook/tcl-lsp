proc p {} {
    upvar 0 target alias
    puts [list [incr alias] $target]
}
p
