proc p {} {
    upvar 0 target alias
    puts [list [lappend alias a] $target]
}
p
