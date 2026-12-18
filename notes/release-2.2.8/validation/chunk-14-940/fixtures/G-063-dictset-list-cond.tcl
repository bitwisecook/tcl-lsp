set ys [list]
foreach i {1 2 3} {
    if {$i % 2} {dict set ys k$i $i}
}
puts [dict size $ys]
