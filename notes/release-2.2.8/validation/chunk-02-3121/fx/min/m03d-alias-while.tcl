proc p {} {
    upvar 0 target alias
    while {[set alias 0] || $target} {break}
}
p
