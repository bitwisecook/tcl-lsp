proc run {} {
    set data [gets stdin]
    lassign [split $data] a b c d
    for {set i 10} {$i > 0} {incr i -1} {
        # do something...
    }
    for {set i 0} {$i < 10} {incr i} {
        # do something...
    }
}
run
