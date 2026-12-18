set ys [list a b]
foreach {i j} {1 2 3 4 5 6} {
    if {$i == 1} {
        set ys [concat $ys [list $i]]
    } elseif {$i == 4} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
