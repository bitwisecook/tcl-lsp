proc p {} {
    set n 0
    for {set it 0} {$it < 2} {incr it} {
        puts [list $x [incr n]]
        set x 1
    }
}
p
