set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
set ys [linsert $ys 0 first]
puts [lindex $ys 0]
