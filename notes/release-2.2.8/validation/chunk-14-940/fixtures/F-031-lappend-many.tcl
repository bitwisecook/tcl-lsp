set ys {}
foreach i {1 2 3 4} {
    if {$i % 2} {lappend ys $i $i $i}
}
puts [llength $ys]
