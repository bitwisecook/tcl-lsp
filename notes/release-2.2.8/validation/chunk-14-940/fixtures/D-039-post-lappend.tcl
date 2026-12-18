set ys {}
foreach i {1 2 3 4 5} {
    if {$i % 2} {lappend ys $i}
}
lappend ys 9
lappend ys 10
puts [llength $ys]
