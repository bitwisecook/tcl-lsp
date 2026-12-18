set ys {}
foreach i {1 2 3 4 5} {
    if {$i == 1} {
        set ys [linsert $ys end $i]
    } elseif {$i == 4} {
        set ys [linsert $ys end $i]
    }
}
puts [llength $ys]
