proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts [list $k [incr a(1)]]
        set k 1
    }
}
p
