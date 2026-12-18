proc p {} {
    set it 0
    while {$it < 2} {
        puts [set a($k) 1]
        set k 1
        incr it
    }
}
p
