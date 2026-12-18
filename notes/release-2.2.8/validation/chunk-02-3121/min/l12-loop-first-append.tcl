proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts [append a($k) x]
        set k 1
    }
}
p
