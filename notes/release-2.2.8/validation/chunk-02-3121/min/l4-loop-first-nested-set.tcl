proc p {} {
    for {set it 0} {$it < 2} {incr it} {
        puts [list $k [set t 1]]
        set k 1
    }
}
p
