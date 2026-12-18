set ys [list]
foreach i {1 2 3} {
    dict incr ys k
}
puts [dict size $ys]
