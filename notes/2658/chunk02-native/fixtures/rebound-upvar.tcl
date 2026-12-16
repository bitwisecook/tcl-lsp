proc p {} {
    rename ::upvar ::original_upvar
    proc ::upvar {args} {}
    upvar 0 target alias
    puts [list [set alias 7] $target]
}
p
