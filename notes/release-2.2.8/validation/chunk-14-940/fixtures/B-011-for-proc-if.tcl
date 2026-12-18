proc run {} {
    set ys {}
    for {set k 0} {$k < 5} {incr k} {
        set i $k
        if {$i % 2} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
