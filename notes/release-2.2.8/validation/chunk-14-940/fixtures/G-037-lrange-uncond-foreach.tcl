set ys [lrange {a b} 0 -1]
foreach i {1 2 3} {
    lappend ys $i
}
puts [llength $ys]
