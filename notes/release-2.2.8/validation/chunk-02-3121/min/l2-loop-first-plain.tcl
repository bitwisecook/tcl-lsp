proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts $k
        set k 1
    }
}
p
