proc run {} {
    set ys {}
    foreach {i j} {1 2 3 4 5 6} {
        lappend ys $i
    }
    return [llength $ys]
}
puts [run]
