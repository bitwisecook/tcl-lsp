set ys [list]
foreach {i j} {1 2 3 4 5 6} {
    if {$i % 2} {
        set ys [concat $ys [list $i]]
    }
}
puts [llength $ys]
