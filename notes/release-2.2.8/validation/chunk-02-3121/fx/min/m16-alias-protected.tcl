proc p {} {
    upvar 0 target alias
    puts [list [catch {set alias 7}] $target]
}
p
