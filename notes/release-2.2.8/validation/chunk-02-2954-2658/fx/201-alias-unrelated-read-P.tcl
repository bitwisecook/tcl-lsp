proc p {} {
upvar 0 target alias
puts [list [set alias 7] $zz]
}
p
