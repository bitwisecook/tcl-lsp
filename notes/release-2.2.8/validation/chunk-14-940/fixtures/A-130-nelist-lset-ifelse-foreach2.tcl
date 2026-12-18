set ys [list a b]
foreach {i j} {1 2 3 4 5 6} {
    if {$i > 2} {
        lset ys 0 $i
    } else {
        set other $i
    }
}
puts $ys
