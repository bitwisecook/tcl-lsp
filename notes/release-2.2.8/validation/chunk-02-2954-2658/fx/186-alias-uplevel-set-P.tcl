proc p {} {
upvar 0 target alias
puts [list [uplevel 0 {set alias 7}] $target]
}
p
