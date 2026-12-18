set ys [list a b]
foreach {i j} {1 2 3 4 5 6} {
    if {$i > 3} break
    if {$i % 2} {
        lset ys 0 $i
    }
}
puts $ys
