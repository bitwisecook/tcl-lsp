proc p {} {
    upvar 0 target alias
    puts [expr {[set alias 7] + $target}]
}
p
