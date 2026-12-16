proc p {} {
    upvar 0 target alias
    rename ::set ::original_set
    proc ::set {args} {return 7}
    puts [list [[list set] alias 7] $target]
}
p
