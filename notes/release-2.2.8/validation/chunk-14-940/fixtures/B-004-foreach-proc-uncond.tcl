proc run {} {
    set ys {}
    foreach i {1 2 3 4 5} {
        lappend ys $i
    }
    return [llength $ys]
}
puts [run]
