proc p {} {
upvar 0 target alias
upvar 0 other alias
puts [list [set alias 7] $target]
}
p
