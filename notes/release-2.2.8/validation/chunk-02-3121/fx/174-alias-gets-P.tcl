proc p {} {
upvar 0 target alias
puts [list [gets stdin alias] $target]
}
p
