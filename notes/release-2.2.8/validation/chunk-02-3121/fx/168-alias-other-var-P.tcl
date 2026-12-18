proc p {} {
upvar 0 other alias
puts [list [set alias 7] $target]
}
p
