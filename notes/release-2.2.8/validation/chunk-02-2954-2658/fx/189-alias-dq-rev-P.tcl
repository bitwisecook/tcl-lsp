proc p {} {
upvar 0 target alias
puts "$target [set alias 7]"
}
p
