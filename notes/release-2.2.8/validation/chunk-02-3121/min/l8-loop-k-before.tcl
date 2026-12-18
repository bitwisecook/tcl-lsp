proc p {} {
    set k 1
    for {set it 0} {$it < 2} {incr it} {
        puts [incr a($k)]
    }
}
p
