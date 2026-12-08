proc b {n} {
    for {set i 10} {$i > 0} {incr i -1} {
        # do something...
    }
}
proc a {} {
    set line [gets stdin]
    b $line
}
