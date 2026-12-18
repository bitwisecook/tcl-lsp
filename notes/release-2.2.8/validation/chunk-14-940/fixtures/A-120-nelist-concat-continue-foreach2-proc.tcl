proc run {} {
    set ys [list a b]
    foreach {i j} {1 2 3 4 5 6} {
        if {$i == 2} continue
        if {$i % 2} {
            set ys [concat $ys [list $i]]
        }
    }
    return [llength $ys]
}
puts [run]
