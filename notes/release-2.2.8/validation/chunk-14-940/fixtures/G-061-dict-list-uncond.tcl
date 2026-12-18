set ys [list]
foreach i {1 2 3} {
    dict lappend ys k $i
}
puts [dict size $ys]
