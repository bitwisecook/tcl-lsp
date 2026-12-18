proc p {} {
    puts [list [incr n] $x]
    set x 1
}
p
