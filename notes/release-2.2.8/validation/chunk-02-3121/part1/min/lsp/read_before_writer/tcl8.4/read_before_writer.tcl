proc p {} {
    puts [list $a [incr n]]
    set a 1
}
p
