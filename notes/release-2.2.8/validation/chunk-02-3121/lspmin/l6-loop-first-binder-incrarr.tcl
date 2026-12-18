proc p {} {
    set key a
    for {set it 0} {$it < 2} {incr it} {
        puts [list $x [incr cnt($key)]]
        set x 1
    }
}
p
