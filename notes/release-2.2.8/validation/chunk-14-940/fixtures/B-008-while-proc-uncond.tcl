proc run {} {
    set ys {}
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        lappend ys $i
    }
    return [llength $ys]
}
puts [run]
