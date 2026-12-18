proc p {} {
proc upvar args {}
upvar 0 target alias
puts [list [set alias 7] $target]
}
p
