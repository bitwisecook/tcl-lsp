set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
    set ys [lrange $ys 0 2]
}
puts [llength $ys]
