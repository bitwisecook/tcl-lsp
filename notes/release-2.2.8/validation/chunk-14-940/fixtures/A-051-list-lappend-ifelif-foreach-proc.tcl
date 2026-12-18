proc run {} {
    set ys [list]
    foreach i {1 2 3 4 5} {
        if {$i == 1} {
            lappend ys $i
        } elseif {$i == 4} {
            lappend ys $i
        }
    }
    return [llength $ys]
}
puts [run]
