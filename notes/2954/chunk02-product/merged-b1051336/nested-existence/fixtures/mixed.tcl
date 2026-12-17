proc p {} {
    puts [list [info exists missing] $missing]
    return ok
}
p
