proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts [list $x [incr n]]
        foreach x {1 2} {}
    }
}
p
