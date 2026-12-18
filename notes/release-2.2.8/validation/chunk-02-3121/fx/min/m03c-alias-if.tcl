proc p {} {
    upvar 0 target alias
    if {[set alias 7] && $target} {}
}
p
