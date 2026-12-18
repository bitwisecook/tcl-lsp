proc run {} {
    set ys {}
    set k 0
    while {$k < 5} {
        incr k
        set i $k
        if {$i % 2} {
            lappend ys $i
        }
    }
    puts [lsearch $ys 3]
    return $ys
}
puts [run]
