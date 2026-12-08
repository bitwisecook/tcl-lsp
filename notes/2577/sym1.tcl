proc a {} {
    set x [gets stdin]
    if {$x > 0} { puts hi }
}
proc b {} {
    for {set i 10} {$i > 0} {incr i -1} {
        # do something...
    }
    for {set i 0} {$i < 10} {incr i} {
        # do something...
    }
}
