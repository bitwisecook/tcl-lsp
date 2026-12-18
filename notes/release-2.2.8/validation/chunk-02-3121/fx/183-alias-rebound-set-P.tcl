proc p {} {
upvar 0 target alias
rename ::set ::orig_set
proc ::set {args} {return 7}
puts [list [set alias 7] $target]
}
p
