proc run {} {
    set ys {}
    foreach {i j} {1 2 3 4 5 6} {
        if {$i % 2} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
