proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        if {$it > 0} {puts [incr a($k)]}
        set k 1
    }
}
p
