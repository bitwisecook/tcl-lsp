set ys [list a b]
foreach i {1 2 3 4 5} {
    if {$i == 2} continue
    if {$i % 2} {
        lset ys 0 $i
    }
}
puts $ys
