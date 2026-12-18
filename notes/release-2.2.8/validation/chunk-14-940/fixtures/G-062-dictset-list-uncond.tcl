set ys [list]
foreach i {1 2 3} {
    dict set ys k$i $i
}
puts [dict size $ys]
