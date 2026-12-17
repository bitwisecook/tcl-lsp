proc p {} {
    puts [list [info exists missing]]
    return ok
}
p
