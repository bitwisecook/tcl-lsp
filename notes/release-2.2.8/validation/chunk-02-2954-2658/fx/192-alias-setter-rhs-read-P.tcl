proc p {} {
upvar 0 target alias
puts [list [set alias $target] 1]
}
p
