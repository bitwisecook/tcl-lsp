proc p {} {
upvar 0 target alias
puts [list [set target 7] $alias]
}
p
