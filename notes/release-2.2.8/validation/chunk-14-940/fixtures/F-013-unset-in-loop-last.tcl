set ys {}
foreach i {1 2 3} {
    if {$i % 2} {lappend ys $i}
    if {$i == 3} {unset ys}
}
puts [info exists ys]
