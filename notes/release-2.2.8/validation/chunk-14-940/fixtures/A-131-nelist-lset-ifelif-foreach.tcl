set ys [list a b]
foreach i {1 2 3 4 5} {
    if {$i == 1} {
        lset ys 0 $i
    } elseif {$i == 4} {
        lset ys 0 $i
    }
}
puts $ys
