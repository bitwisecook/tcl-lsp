proc p {} {
    upvar 0 target alias
    puts [list [append alias a] $target]
}
p
