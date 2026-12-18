proc run {} {
    set ys {a b}
    foreach i {1 2 3 4 5} {
        if {$i % 2} {
            set ys [linsert $ys end $i]
        }
    }
    return [llength $ys]
}
puts [run]
