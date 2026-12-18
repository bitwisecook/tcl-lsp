proc run {} {
    set ys {}
    foreach {i j} {1 2 3 4 5 6} {
        if {$i > 3} break
        if {$i % 2} {
            set ys [linsert $ys end $i]
        }
    }
    return [llength $ys]
}
puts [run]
